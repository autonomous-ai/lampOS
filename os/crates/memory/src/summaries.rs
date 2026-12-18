//! Nightly summaries (#9395, behind the voice's
//! `LAMP_MEMORY_NIGHTLY_SUMMARY`, on in the product, #9674): one short "who this person is" summary
//! per known person, rewritten by the voice's night thread after that
//! person's day was applied, from the previous summary and the person's
//! current nightly items (what pass B already checked and kept), never from
//! an exchange.
//!
//! Split as a weekly chapter is (`chapters.rs`): `summary_prepare` gives a
//! bounded input and a job that keeps only ids, the voice asks the lamp's
//! model, and `summary_apply` checks the one summary it proposes with the
//! chapter's rules (`chapters::check`: cites of the job's items, `grounded`,
//! `private_kind`) and a byte cap the job set (the owner's larger), and
//! keeps it in place of the previous one, or counts why not and leaves the
//! previous one. A summary rests on every item its job gave and on all the
//! one it replaced rested on: any of those rows going (a forget of it or of
//! what it rests on, its own expiry, forget everything, forgetting the
//! person) takes the summary ([`gone`], from `days::erase`), and so does
//! one found gone, forgotten under an older build ([`stale`]). Only a known
//! person's own scope: the room, a rules scope and an unknown speaker are
//! `bad_person`. A summary is never searched or listed; `summary` reads it,
//! and a rich session note asked with `nightly_summary` (the voice's
//! `LAMP_MEMORY_NOTE_NIGHTLY_SUMMARY`) holds the person's own first, as
//! `"about"` (`Days::session_open_rich`). No model is called here and
//! nothing is spoken or shown. The contract is `docs/memory-days.md`, "Nightly summaries".
use crate::{
    chapters::check,
    days::{Days, Error, Result, ensure_person},
    nightly::{DAY_MS, bad, known},
    store::{Day, Person},
    strength::Strength,
};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};

/// A summary's text at most, in bytes: the lamp's owner's, and anyone
/// else's (every person's on a lamp with no owner).
pub const OWNER_BYTES: usize = 4_096;
pub const OTHER_BYTES: usize = 1_024;
/// `about_me`'s lines at most (#9774).
pub const ABOUT_ME_LINES: usize = 6;
/// `about_me`'s lines at most with [`ABOUT_ME_MORE_SWITCH`]: the same
/// newest first, so the first [`ABOUT_ME_LINES`] are as without it. 24, not
/// 12: on three 1208k corpus store dumps a person held 11 to 21 such lines,
/// and a line from the first things they told about themselves sat as far
/// down as 17th (memory-builder `score-v2/ABOUTME-FIX.md:46-47`).
pub const ABOUT_ME_MORE_LINES: usize = 24;
/// `LAMP_MEMORY_ABOUT_ME_MORE` (#9388, 1208j replay, 1208k ids dump):
/// `about_me` answers up to [`ABOUT_ME_MORE_LINES`]. The voice tells them
/// a tool answer's bytes at a time (`remember::about_me_page`), the rest on
/// recall's next `page`. Off unless [`Days::enable_about_me_more`].
pub const ABOUT_ME_MORE_SWITCH: &str = "LAMP_MEMORY_ABOUT_ME_MORE";

/// Whether [`ABOUT_ME_MORE_SWITCH`]'s value turns it on: exactly `on`.
pub fn about_me_more_set(value: Option<&str>) -> bool {
    value == Some("on")
}
/// `about_me`'s thread lines at most with [`ABOUT_ME_THREADS_SWITCH`].
pub const ABOUT_ME_THREAD_LINES: usize = 12;
/// `about_me`'s fact lines at most with [`ABOUT_ME_THREADS_SWITCH`]. With
/// the 24 others and 12 threads, 60 lines of at most 300 bytes (a fact's
/// claim, a kept text) and a 4,096-byte summary stay well within the 40,960
/// bytes the voice reads of the answer (`remember::HITS_ANSWER_BYTES`).
pub const ABOUT_ME_FACT_LINES: usize = 24;
/// `LAMP_MEMORY_ABOUT_ME_THREADS` (#9774, 1208m ids dumps): `about_me` also
/// answers up to [`ABOUT_ME_FACT_LINES`] of the person's own nightly `fact`
/// observations they said, with no end day (never a `plan` or `maybe`, by
/// the night's label or by the claim's own words, [`Strength::of`]; kind
/// `fact`), then up to [`ABOUT_ME_THREAD_LINES`] of their
/// `thread` observations, each newest first, after its other lines, so the
/// voice's pages tell the threads last, after the facts. The night files
/// much of what a person told about themselves as a thread or a fact, never
/// as a profile line: on the 13 about-me asks of the 1208m ON arms, 17 of the
/// 41 asked lines reached only thread lines; on both te1211e about-me asks
/// (2 of 2: priscilla, kit-corpus17f out-rowbatch-1332594352 request 42;
/// rafael, out-rowbatch-1522414352 request 85) the note reached 5 of the 6
/// asked exchanges, 4 of them only through a profile line, and told none of
/// the asked fact lines; with the facts, 6 of 6 (memory-builder
/// `score-v2/aboutme-facts/sim.py`). Facts first costs thread lines: on the
/// 1208m asks (every fact counted, each when-said as the lamp writes it),
/// 30 of 41 asked lines and all of an ask's lines for 6 of 13 asks in 3,594
/// bytes of room (33 and 7 with threads straight after the 24), and 22 of 41
/// and 2 of 13 beside a 1,500-byte summary (25 and 5), memory-builder
/// `score-v2/aboutme14/sim3b.py`. Off unless
/// [`Days::enable_about_me_threads`].
pub const ABOUT_ME_THREADS_SWITCH: &str = "LAMP_MEMORY_ABOUT_ME_THREADS";
/// A summary's input at most: items, and encoded bytes with the previous
/// summary.
pub const SUMMARY_ITEMS: usize = 64;
pub const SUMMARY_INPUT_BYTES: usize = 32 * 1024;
/// A summary's cites at most.
pub const SUMMARY_CITES: usize = 32;
/// The kinds a summary is made from; feelings only when the voice sends
/// `feelings:true` (its `LAMP_MEMORY_NIGHTLY_FEELINGS`).
const FROM: &str = "('episode','fact','profile','ahead')";
const FROM_FEELINGS: &str = "('episode','fact','profile','ahead','feeling')";

fn job_number(job: &str) -> Result<u64> {
    job.strip_prefix('s')
        .and_then(|n| n.parse::<u64>().ok())
        .filter(|n| *n > 0 && *n < i64::MAX as u64)
        .ok_or_else(|| bad("invalid summary job ID"))
}

/// The person's current summary: (its job, text).
fn current(db: &rusqlite::Connection, person: &Person) -> Result<Option<(u64, String)>> {
    Ok(db
        .query_row(
            "SELECT job,text FROM summaries WHERE person=?",
            [person.as_str()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}

impl Days {
    /// `summary_prepare`: `person`'s current summary and current nightly
    /// items, profile lines first and then the newest, at most
    /// [`SUMMARY_ITEMS`] and [`SUMMARY_INPUT_BYTES`]; `None` with none.
    /// `owner` sets the job's cap ([`OWNER_BYTES`], else [`OTHER_BYTES`]).
    pub fn summary_prepare(
        &mut self,
        person: &Person,
        owner: bool,
        feelings: bool,
    ) -> Result<Option<Value>> {
        known(person)?;
        let from = if feelings { FROM_FEELINGS } else { FROM };
        let cap = if owner { OWNER_BYTES } else { OTHER_BYTES };
        ensure_person(&self.db, person)?;
        let tx = self.db.transaction()?;
        let rows = tx
            .prepare(&format!("SELECT e.id,n.kind,e.day,e.text,n.detail FROM entries e JOIN nightly_items n ON n.rid=e.rid WHERE e.person=?1 AND e.active=1 AND n.kind IN {from} ORDER BY n.kind='profile' DESC,e.at_unix_ms DESC,e.id DESC"))?
            .query_map([person.as_str()], |r| {
                Ok((
                    r.get::<_, u64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        stale(&tx)?;
        let previous = current(&tx, person)?;
        let mut input = json!({"job":"s0000000000000000000","person":person.as_str(),
            "most_bytes":cap,"previous":previous.as_ref().map(|(_, text)| text),"items":[]});
        let mut bytes = input.to_string().len();
        let mut items = vec![];
        for (id, kind, day, text, detail) in rows {
            let item = crate::nightly::told(id, &kind, &day, &text, &detail);
            let size = item.to_string().len() + 1;
            if items.len() == SUMMARY_ITEMS || bytes + size > SUMMARY_INPUT_BYTES {
                break;
            }
            bytes += size;
            items.push(item);
        }
        if items.is_empty() {
            return Ok(None);
        }
        let ids: Vec<u64> = items.iter().filter_map(|i| i["id"].as_u64()).collect();
        let ids_text = serde_json::to_string(&ids).map_err(|_| bad("encoding"))?;
        // One job a person: a newer prepare makes the older one stale.
        tx.execute("DELETE FROM summary_jobs WHERE person=?", [person.as_str()])?;
        tx.execute(
            "INSERT INTO summary_jobs(person,at_unix_ms,ids,prev,cap,state) VALUES(?1,?2,?3,?4,?5,'pending')",
            params![
                person.as_str(),
                self.now,
                ids_text,
                previous.map_or(0, |(job, _)| job),
                cap as u64
            ],
        )?;
        let job = tx.last_insert_rowid();
        tx.commit()?;
        input["job"] = json!(format!("s{job}"));
        input["items"] = Value::Array(items);
        Ok(Some(input))
    }

    /// `summary_apply`: the one summary of `proposal` (`{"summary":{"text",
    /// "cites"}}`) checked and kept in place of the previous one, or
    /// dropped, its reason counted, and the previous one left.
    pub fn summary_apply(&mut self, person: &Person, job: &str, proposal: &Value) -> Result<Value> {
        known(person)?;
        let job = job_number(job)?;
        let now = self.now;
        let night = Day::at(now, &self.local)
            .ok_or_else(|| Error::new("bad_day", "the clock is outside the calendar"))?
            .to_string();
        let tx = self.db.transaction()?;
        let saved: Option<(String, String, u64, u64, String)> = tx
            .query_row(
                "SELECT state,ids,prev,cap,result FROM summary_jobs WHERE job=? AND person=?",
                params![job, person.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?;
        let Some((state, ids, prev, cap, result)) = saved else {
            return Err(Error::new(
                "stale",
                "the summary job is gone or belongs to another person",
            ));
        };
        if state == "done" {
            return serde_json::from_str(&result)
                .map_err(|_| bad("stored summary result is invalid"));
        }
        let given: Vec<u64> =
            serde_json::from_str(&ids).map_err(|_| bad("stored summary job is invalid"))?;
        let previous = current(&tx, person)?;
        let checked = match check(
            &tx,
            person,
            &given,
            proposal.get("summary"),
            cap as usize,
            SUMMARY_CITES,
            // The job gave feelings only when the prepare was sent them.
            FROM_FEELINGS,
        )? {
            // The summary the model was given went since (a forget): what
            // it carried over may be forgotten.
            Ok(_) if previous.as_ref().map_or(0, |(job, _)| *job) != prev => Err("forgotten"),
            checked => checked,
        };
        let answer = match checked {
            Ok((text, _, edges)) => {
                let cites: Vec<u64> = proposal["summary"]["cites"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_u64)
                    .collect();
                // What the previous summary rested on and is still there,
                // the new one rests on too: it may carry it over. A row gone
                // (an expiry retires it) is not inherited, so the set holds
                // only live rows, never every row since the first night.
                let rids: Vec<i64> = tx
                    .query_row(
                        "SELECT rids FROM summaries WHERE person=?",
                        [person.as_str()],
                        |r| r.get::<_, String>(0),
                    )
                    .optional()?
                    .and_then(|rids| serde_json::from_str(&rids).ok())
                    .unwrap_or_default();
                let mut live = vec![];
                for rid in rids {
                    if tx.query_row(
                        "SELECT EXISTS (SELECT 1 FROM entries WHERE rid=?)",
                        [rid],
                        |r| r.get::<_, bool>(0),
                    )? {
                        live.push(rid);
                    }
                }
                let mut rids = live;
                rids.extend(edges);
                rids.sort_unstable();
                rids.dedup();
                tx.execute(
                    "INSERT OR REPLACE INTO summaries(person,job,night,at_unix_ms,text,cites,rids) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                    params![
                        person.as_str(),
                        job,
                        night,
                        now,
                        text,
                        json!(cites).to_string(),
                        json!(rids).to_string()
                    ],
                )?;
                json!({"ok":true,"accepted":1,"reasons":{}})
            }
            Err("none") => json!({"ok":true,"accepted":0,"reasons":{}}),
            Err(reason) => json!({"ok":true,"accepted":0,"reasons":{reason:1}}),
        };
        tx.execute(
            "UPDATE summary_jobs SET state='done',result=?2,at_unix_ms=?3 WHERE job=?1",
            params![job, answer.to_string(), now],
        )?;
        tx.commit()?;
        Ok(answer)
    }

    /// `summary`: `person`'s current summary (`{"text","night","cites"}`),
    /// or `None`. Only a known person's own; for the session note's
    /// summary section (#9389), never read out or listed.
    pub fn summary(&mut self, person: &Person) -> Result<Option<Value>> {
        known(person)?;
        stale(&self.db)?;
        Ok(self
            .db
            .query_row(
                "SELECT text,night,cites FROM summaries WHERE person=?",
                [person.as_str()],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()?
            .map(|(text, night, cites)| {
                json!({"text":text,"night":night,
                    "cites":serde_json::from_str::<Value>(&cites).unwrap_or(json!([]))})
            }))
    }

    /// `about_me` (#9774, the voice's `LAMP_MEMORY_ABOUT_ME_TOLD`): a known
    /// person's own current summary ([`Self::summary`]'s, or null) and up to
    /// [`ABOUT_ME_LINES`] ([`ABOUT_ME_MORE_LINES`] with
    /// [`ABOUT_ME_MORE_SWITCH`]) of their own kept things, preferences and
    /// profile lines (`{"id","at_unix_ms","kind","text"}`, a preference or
    /// profile line with its `category` too), newest first, in one
    /// answer; with [`ABOUT_ME_THREADS_SWITCH`], then up to
    /// [`ABOUT_ME_FACT_LINES`] of their said fact observations with no end
    /// day whose words read as said ([`Strength::of`]; kind `fact`), then
    /// up to [`ABOUT_ME_THREAD_LINES`] of their thread observations, each
    /// newest first.
    /// With `run` r over 0 (#9774, the voice's recall pages): in place of
    /// those, each kind's r-th next run of as many lines (the 25th to 48th
    /// newest kept, preference and profile lines for run 1, and so on), and
    /// no summary; each line names its `run`, and `more` says whether any
    /// kind has a line past run r. One run an answer, so an answer never
    /// grows with r (Reviewer-lead's P3-2 on #11489).
    /// Only their own scope: the room, a rules scope and an unknown speaker
    /// are `bad_person`. An app's fact is not theirs (as `kept`).
    pub fn about_me(&mut self, person: &Person, run: usize) -> Result<Value> {
        let page = run.saturating_add(1);
        let summary = if run == 0 {
            self.summary(person)?
        } else {
            None
        };
        let most = if self.about_me_more {
            ABOUT_ME_MORE_LINES
        } else {
            ABOUT_ME_LINES
        };
        // An observation carries its category: the voice tells a preference
        // or profile line, which lasts as a fact does, without when it was
        // said (`remember::about_me_lines`).
        let mut statement = self.db.prepare("SELECT id,at_unix_ms,kind,text,CASE WHEN kind='observation' THEN category END FROM entries WHERE person=?1 AND active=1 AND (kind='kept' OR (kind='observation' AND category IN ('preference','profile'))) AND rid NOT IN (SELECT rid FROM app_facts) ORDER BY at_unix_ms DESC,id DESC LIMIT ?2")?;
        let lines = statement
            .query_map(
                params![
                    person.as_str(),
                    most.saturating_mul(page)
                        .saturating_add(1)
                        .min(i64::MAX as usize) as i64
                ],
                |r| {
                    let mut line = json!({"id":r.get::<_, u64>(0)?,"at_unix_ms":r.get::<_, u64>(1)?,
                    "kind":r.get::<_, String>(2)?,"text":r.get::<_, String>(3)?});
                    if let Some(category) = r.get::<_, Option<String>>(4)? {
                        line["category"] = json!(category);
                    }
                    Ok(line)
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut kinds = vec![(most, lines)];
        if self.about_me_threads {
            // A fact is told without when it was said and without a strength
            // label (the voice reads the kind), so it carries its own kind and
            // is only one the person said, with no end day: never a `plan`
            // (it ends in 14 days), a `maybe` or a fact valid until a day,
            // nor one whose own words read as a plan or a maybe
            // (`Strength::of`, as every read path labels a line), dropped
            // before the cap.
            for (kind, category, only, most) in [
                (
                    "'fact'",
                    "fact",
                    " AND rid IN (SELECT rid FROM nightly_items WHERE kind='fact' AND expires IS NULL AND json_extract(detail,'$.strength')='said')",
                    ABOUT_ME_FACT_LINES,
                ),
                ("kind", "thread", "", ABOUT_ME_THREAD_LINES),
            ] {
                let mut statement = self.db.prepare(&format!("SELECT id,at_unix_ms,{kind},text FROM entries WHERE person=?1 AND active=1 AND kind='observation' AND category=?2{only} AND rid NOT IN (SELECT rid FROM app_facts) ORDER BY at_unix_ms DESC,id DESC"))?;
                let more = statement
                    .query_map(params![person.as_str(), category], |r| {
                        Ok(
                            json!({"id":r.get::<_, u64>(0)?,"at_unix_ms":r.get::<_, u64>(1)?,
                            "kind":r.get::<_, String>(2)?,"text":r.get::<_, String>(3)?}),
                        )
                    })?
                    .filter(|line| {
                        category != "fact"
                            || line.as_ref().ok().is_none_or(|line| {
                                Strength::of(line["text"].as_str().unwrap_or_default())
                                    == Strength::Said
                            })
                    })
                    .take(most.saturating_mul(page).saturating_add(1))
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                kinds.push((most, more));
            }
        }
        // Each kind is read one line past run r: `more` when any kind has a
        // line past it, so the voice says older lines are left only when
        // they are (Reviewer-lead's P2-3 on #11489).
        let more = kinds
            .iter()
            .any(|(most, kind)| kind.len() > most.saturating_mul(page));
        let mut lines: Vec<Value> = vec![];
        for (most, kind) in &kinds {
            lines.extend(
                kind.iter()
                    .skip(run.saturating_mul(*most))
                    .take(*most)
                    .map(|line| {
                        let mut line = line.clone();
                        line["run"] = json!(run);
                        line
                    }),
            );
        }
        Ok(json!({"ok":true,"summary":summary,"entries":lines,"more":more}))
    }
}

/// Expiry (`maintain`), before [`gone`]: a doomed row only ages out, so it
/// leaves the source set of every summary resting on it and the summary
/// stays (as a weekly chapter does). A forget does not come here: it still
/// takes the summary.
pub(crate) fn retire(tx: &rusqlite::Transaction<'_>) -> Result<()> {
    tx.execute(
        "UPDATE summaries SET rids=(SELECT json_group_array(j.value) FROM json_each(summaries.rids) j WHERE j.value NOT IN (SELECT rid FROM doomed)) WHERE EXISTS (SELECT 1 FROM json_each(summaries.rids) j WHERE j.value IN (SELECT rid FROM doomed))",
        [],
    )?;
    Ok(())
}

/// Every summary resting on a doomed row goes, in the caller's transaction
/// before the rows are erased (`days::erase`): a forget, an item giving
/// way, forget everything. An expiry retired its rows first ([`retire`]).
pub(crate) fn gone(tx: &rusqlite::Transaction<'_>) -> Result<()> {
    tx.execute(
        "DELETE FROM summaries WHERE EXISTS (SELECT 1 FROM json_each(summaries.rids) j WHERE j.value IN (SELECT rid FROM doomed))",
        [],
    )?;
    Ok(())
}

/// Every summary resting on a row no longer there goes: one a build with no
/// summaries (an older one, after a put-back or a rollback) forgot passed
/// [`gone`] over. At start-up (`Days::open`) and before a summary is told
/// (`summary`, `summary_prepare`).
pub(crate) fn stale(db: &rusqlite::Connection) -> Result<()> {
    db.execute(
        "DELETE FROM summaries WHERE EXISTS (SELECT 1 FROM json_each(summaries.rids) j WHERE NOT EXISTS (SELECT 1 FROM entries e JOIN nightly_items n ON n.rid=e.rid WHERE e.rid=j.value))",
        [],
    )?;
    Ok(())
}

/// Expiry: summary jobs past a day go (their summaries stay).
pub(crate) fn expire(tx: &rusqlite::Transaction<'_>, now: u64) -> Result<()> {
    tx.execute(
        "DELETE FROM summary_jobs WHERE at_unix_ms<?",
        [now.saturating_sub(DAY_MS)],
    )?;
    Ok(())
}

/// A person's summary and jobs (every person's for `None`), on
/// `forget_all` and `forget_person`.
pub(crate) fn empty(tx: &rusqlite::Transaction<'_>, person: Option<&Person>) -> Result<()> {
    for table in ["summary_jobs", "summaries"] {
        tx.execute(
            &format!("DELETE FROM {table} WHERE ?1 IS NULL OR person=?1"),
            [person.map(Person::as_str)],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{days_protocol::answer, store::Options};
    use std::{fs, path::PathBuf};

    /// Tuesday 2026-10-13, 00:00 UTC.
    const NOW: u64 = 1_791_849_600_000;
    const MAI: &str = "p-0123456789abcdef";
    const LAN: &str = "p-fedcba9876543210";
    const GOOD: &str = "Mai works at the city library shelving history books; her sister Lan visited for a pottery class.";

    struct Scratch(PathBuf, Days);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("lamp-summaries-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            let store = Days::open(
                Options {
                    dir: dir.clone(),
                    keep_days: 30,
                    local: crate::store::LocalTime::Offset(0),
                },
                NOW,
            )
            .unwrap();
            Self(dir, store)
        }

        fn ask(&mut self, request: Value, now: u64) -> Value {
            serde_json::from_str(&answer(&mut self.1, request.to_string().as_bytes(), now).line)
                .unwrap()
        }

        /// `who`'s day `days_ago`: their lines, and the items `items` (a
        /// nightly proposal, ids by place) proposes on them; the kept
        /// items' ids and the lines' ids.
        fn day(
            &mut self,
            who: &str,
            days_ago: u64,
            lines: &[&str],
            items: impl Fn(&[u64]) -> Value,
        ) -> (Vec<u64>, Vec<u64>) {
            let person = Person::new(who).unwrap();
            let day_ms = NOW - days_ago * DAY_MS;
            let ids: Vec<u64> = lines
                .iter()
                .enumerate()
                .map(|(n, heard)| {
                    self.1
                        .append(&person, day_ms + 3_600_000 + n as u64, heard, "Nice.", &[])
                        .unwrap()
                })
                .collect();
            let day = Day::at(day_ms, &crate::store::LocalTime::Offset(0))
                .unwrap()
                .to_string();
            let input = self.ask(json!({"op":"nightly_prepare","person":who,"day":day}), NOW);
            let got = self.ask(
                json!({"op":"nightly_apply","person":who,"job":input["input"]["job"],"proposal":items(&ids)}),
                NOW,
            );
            assert_eq!(got["reasons"], json!({}), "{got}");
            let kept = got["ids"]
                .as_array()
                .unwrap()
                .iter()
                .map(|id| id.as_u64().unwrap())
                .collect();
            (kept, ids)
        }

        /// Mai's two days: the library job, and her sister's visit.
        fn mai(&mut self) -> (Vec<u64>, Vec<u64>) {
            let (mut items, mut lines) = self.day(
                MAI,
                2,
                &["I started at the city library today.", "I shelve the history books."],
                |ids| {
                    json!({
                        "episodes":[{"first":ids[0],"last":ids[1],"topic":"new library job","gist":"Started work at the city library, shelving history books."}],
                        "facts":[{"kind":"work","claim":"Works at the city library.","cites":[ids[0]]}]
                    })
                },
            );
            let (more, more_lines) = self.day(
                MAI,
                1,
                &["My sister Lan visited and we went to a pottery class."],
                |ids| {
                    json!({"facts":[{"kind":"person","claim":"Sister Lan visited; they went to a pottery class.","cites":[ids[0]]}]})
                },
            );
            items.extend(more);
            lines.extend(more_lines);
            (items, lines)
        }

        fn prepare(&mut self, who: &str, owner: bool) -> Value {
            self.ask(
                json!({"op":"summary_prepare","person":who,"owner":owner}),
                NOW + 10,
            )
        }

        fn apply(&mut self, who: &str, job: &Value, proposal: Value) -> Value {
            self.ask(
                json!({"op":"summary_apply","person":who,"job":job,"proposal":proposal}),
                NOW + 20,
            )
        }

        /// A summary of `text` citing `cites`, prepared and applied.
        fn summed(&mut self, who: &str, owner: bool, text: &str, cites: &[u64]) -> Value {
            let input = self.prepare(who, owner);
            self.apply(
                who,
                &input["input"]["job"],
                json!({"summary":{"text":text,"cites":cites}}),
            )
        }

        fn summary(&mut self, who: &str) -> Value {
            self.ask(json!({"op":"summary","person":who}), NOW + 30)["summary"].clone()
        }

        /// The store closed and opened again, as on a restart.
        fn reopen(&mut self) {
            let options = |dir: PathBuf| Options {
                dir,
                keep_days: 30,
                local: crate::store::LocalTime::Offset(0),
            };
            let spare = self.0.with_extension("spare");
            drop(std::mem::replace(
                &mut self.1,
                Days::open(options(spare.clone()), NOW).unwrap(),
            ));
            self.1 = Days::open(options(self.0.clone()), NOW).unwrap();
            let _ = fs::remove_dir_all(spare);
        }

        /// `id`'s row deleted as a build with no summaries forgets it,
        /// passing `gone` over.
        fn deleted_by_an_older_build(&mut self, who: &str, id: u64) {
            self.1
                .db
                .execute_batch(&format!(
                    "PRAGMA foreign_keys=OFF; DELETE FROM entries WHERE person='{who}' AND id={id}; PRAGMA foreign_keys=ON;"
                ))
                .unwrap();
        }

        fn summaries(&self) -> u64 {
            self.1
                .db
                .query_row("SELECT count(*) FROM summaries", [], |r| r.get(0))
                .unwrap()
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_persons_items_make_one_summary_that_cites_them_and_replaces_the_last() {
        let mut s = Scratch::new("made");
        assert_eq!(s.prepare(MAI, false)["reason"], "nothing");
        assert_eq!(s.summary(MAI), Value::Null);
        let (items, _) = s.mai();
        let input = s.prepare(MAI, false);
        let given: Vec<u64> = input["input"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["id"].as_u64().unwrap())
            .collect();
        assert_eq!(given.len(), 3, "{input}");
        assert!(items.iter().all(|id| given.contains(id)));
        assert_eq!(input["input"]["previous"], Value::Null);
        assert_eq!(input["input"]["most_bytes"], OTHER_BYTES);
        // The job keeps ids only, never words.
        let job: String =
            s.1.db
                .query_row("SELECT ids FROM summary_jobs", [], |r| r.get(0))
                .unwrap();
        assert!(!job.contains("library"));
        let got = s.apply(
            MAI,
            &input["input"]["job"],
            json!({"summary":{"text":GOOD,"cites":items}}),
        );
        assert_eq!(got, json!({"ok":true,"accepted":1,"reasons":{}}));
        // Applied again: the same answer, nothing written twice.
        assert_eq!(s.apply(MAI, &input["input"]["job"], json!({})), got);
        let summary = s.summary(MAI);
        assert_eq!(summary["text"], GOOD);
        assert_eq!(summary["night"], "2026-10-13");
        assert_eq!(summary["cites"], json!(items));
        // The next night's job is given it, and its summary replaces it.
        let next = s.prepare(MAI, false);
        assert_eq!(next["input"]["previous"], GOOD);
        let newer = "Mai works at the city library.";
        let got = s.apply(
            MAI,
            &next["input"]["job"],
            json!({"summary":{"text":newer,"cites":[items[0]]}}),
        );
        assert_eq!(got["accepted"], 1, "{got}");
        assert_eq!(s.summary(MAI)["text"], newer);
        let rows: u64 =
            s.1.db
                .query_row("SELECT count(*) FROM summaries", [], |r| r.get(0))
                .unwrap();
        assert_eq!(rows, 1);
        // An older job, made stale by a newer prepare.
        let old = s.prepare(MAI, false)["input"]["job"].clone();
        s.prepare(MAI, false);
        assert_eq!(s.apply(MAI, &old, json!({}))["error"], "stale");
    }

    #[test]
    fn a_summary_is_checked_alone_and_a_dropped_one_leaves_the_last() {
        let mut s = Scratch::new("checks");
        let (items, _) = s.mai();
        assert_eq!(s.summed(MAI, false, GOOD, &items)["accepted"], 1);
        let long = "library ".repeat(OTHER_BYTES / 8 + 1);
        let too_many: Vec<u64> = (1..=SUMMARY_CITES as u64 + 1).collect();
        for (proposal, reason) in [
            (json!({"summary":{"text":"","cites":[items[0]]}}), "shape"),
            (json!({"summary":{"text":long,"cites":[items[0]]}}), "shape"),
            (
                json!({"summary":{"text":"Library\u{7}work.","cites":[items[0]]}}),
                "shape",
            ),
            (json!({"summary":{"text":GOOD,"cites":[]}}), "shape"),
            (
                json!({"summary":{"text":GOOD,"cites":[items[0], items[0]]}}),
                "shape",
            ),
            (json!({"summary":{"text":GOOD,"cites":too_many}}), "shape"),
            (json!({"summary":{"text":GOOD}}), "shape"),
            (
                json!({"summary":{"text":GOOD,"cites":[999]}}),
                "unknown_source",
            ),
            (
                json!({"summary":{"text":"Planned a skydiving trip to Peru with the mountain club.","cites":items}}),
                "grounded",
            ),
            (
                json!({"summary":{"text":"Works at the city library; worried about her blood pressure medicine.","cites":items}}),
                "private_kind",
            ),
        ] {
            let job = s.prepare(MAI, false)["input"]["job"].clone();
            let got = s.apply(MAI, &job, proposal.clone());
            assert_eq!(got["reasons"], json!({reason:1}), "{proposal}: {got}");
            assert_eq!(got["accepted"], 0);
            assert_eq!(s.summary(MAI)["text"], GOOD, "the last one stays");
        }
        // Nothing proposed: closed, the last one stays.
        let job = s.prepare(MAI, false)["input"]["job"].clone();
        assert_eq!(
            s.apply(MAI, &job, json!({})),
            json!({"ok":true,"accepted":0,"reasons":{}})
        );
        assert_eq!(s.summary(MAI)["text"], GOOD);
    }

    #[test]
    fn the_owners_cap_is_four_kilobytes_anyone_elses_one() {
        let mut s = Scratch::new("caps");
        let (items, _) = s.mai();
        // About 2 KB, every word in what it cites.
        let text = "Works at the city library shelving history books. ".repeat(40);
        assert!(text.len() > OTHER_BYTES && text.len() <= OWNER_BYTES);
        let other = s.summed(MAI, false, &text, &items);
        assert_eq!(other["reasons"], json!({"shape":1}), "{other}");
        assert_eq!(s.prepare(MAI, true)["input"]["most_bytes"], OWNER_BYTES);
        let owner = s.summed(MAI, true, &text, &items);
        assert_eq!(owner["accepted"], 1, "{owner}");
        let over = "Works at the city library shelving history books. ".repeat(90);
        assert!(over.len() > OWNER_BYTES);
        assert_eq!(
            s.summed(MAI, true, &over, &items)["reasons"],
            json!({"shape":1})
        );
    }

    #[test]
    fn a_forget_of_anything_under_it_takes_it() {
        let mut s = Scratch::new("forget");
        // A cited item's line.
        let (items, lines) = s.mai();
        assert_eq!(s.summed(MAI, false, GOOD, &items)["accepted"], 1);
        s.ask(json!({"op":"forget","person":MAI,"id":lines[2]}), NOW + 40);
        assert_eq!(s.summary(MAI), Value::Null);
        // An item given but not cited: the model read it.
        let mut s = Scratch::new("forget-uncited");
        let (items, lines) = s.mai();
        assert_eq!(s.summed(MAI, false, GOOD, &items[..2])["accepted"], 1);
        s.ask(json!({"op":"forget","person":MAI,"id":lines[2]}), NOW + 40);
        assert_eq!(s.summary(MAI), Value::Null);
        // Carried over: an item the first summary rests on, past what the
        // second job gives (closed here by hand), still takes the second.
        let mut s3 = Scratch::new("forget-carried");
        let (first, first_lines) = s3.day(
            MAI,
            2,
            &["I started at the city library today."],
            |ids| json!({"facts":[{"kind":"work","claim":"Works at the city library.","cites":[ids[0]]}]}),
        );
        assert_eq!(
            s3.summed(MAI, false, "Works at the city library.", &first)["accepted"],
            1
        );
        s3.1.db
            .execute(
                "UPDATE entries SET active=0 WHERE person=?1 AND id=?2",
                params![MAI, first[0]],
            )
            .unwrap();
        let (second, _) = s3.day(
            MAI,
            1,
            &["My sister Lan visited and we went to a pottery class."],
            |ids| json!({"facts":[{"kind":"person","claim":"Sister Lan visited; they went to a pottery class.","cites":[ids[0]]}]}),
        );
        let input = s3.prepare(MAI, false);
        assert_eq!(input["input"]["items"].as_array().unwrap().len(), 1);
        let got = s3.apply(
            MAI,
            &input["input"]["job"],
            json!({"summary":{"text":"Works at the city library; sister Lan visited for a pottery class.","cites":second}}),
        );
        assert_eq!(got["accepted"], 1, "{got}");
        s3.ask(
            json!({"op":"forget","person":MAI,"id":first_lines[0]}),
            NOW + 40,
        );
        assert_eq!(s3.summary(MAI), Value::Null);
    }

    #[test]
    fn a_forget_during_the_pass_drops_it() {
        let mut s = Scratch::new("pass");
        let (items, lines) = s.mai();
        let input = s.prepare(MAI, false);
        s.ask(json!({"op":"forget","person":MAI,"id":lines[2]}), NOW + 15);
        let got = s.apply(
            MAI,
            &input["input"]["job"],
            json!({"summary":{"text":GOOD,"cites":&items[..2]}}),
        );
        assert_eq!(got["reasons"], json!({"forgotten":1}), "{got}");
        assert_eq!(s.summary(MAI), Value::Null);
        // The previous summary forgotten during the pass: what it carried
        // may be forgotten.
        let mut s = Scratch::new("pass-previous");
        let (items, _) = s.mai();
        assert_eq!(s.summed(MAI, false, GOOD, &items)["accepted"], 1);
        let input = s.prepare(MAI, false);
        s.1.db.execute("DELETE FROM summaries", []).unwrap();
        let got = s.apply(
            MAI,
            &input["input"]["job"],
            json!({"summary":{"text":GOOD,"cites":items}}),
        );
        assert_eq!(got["reasons"], json!({"forgotten":1}), "{got}");
    }

    #[test]
    fn a_row_gone_under_an_older_build_takes_it_on_reading_and_on_start_up() {
        // Read before any restart: never told.
        let mut s = Scratch::new("older-read");
        let (items, _) = s.mai();
        assert_eq!(s.summed(MAI, false, GOOD, &items)["accepted"], 1);
        s.deleted_by_an_older_build(MAI, items[0]);
        assert_eq!(s.summary(MAI), Value::Null);
        assert_eq!(s.summaries(), 0);
        // On start-up: Mai's goes, Lan's, every row still there, stays.
        let mut s = Scratch::new("older-start");
        let (items, _) = s.mai();
        assert_eq!(s.summed(MAI, false, GOOD, &items)["accepted"], 1);
        let (jazz, _) = s.day(LAN, 1, &["I play jazz piano on Fridays."], |ids| {
            json!({"facts":[{"kind":"habit","claim":"Plays jazz piano on Fridays.","cites":[ids[0]]}]})
        });
        let theirs = "Plays jazz piano on Fridays.";
        assert_eq!(s.summed(LAN, false, theirs, &jazz)["accepted"], 1);
        s.deleted_by_an_older_build(MAI, items[2]);
        assert_eq!(s.summaries(), 2);
        s.reopen();
        assert_eq!(s.summaries(), 1);
        assert_eq!(s.summary(MAI), Value::Null);
        assert_eq!(s.summary(LAN)["text"], theirs);
    }

    #[test]
    fn forgetting_everything_or_the_person_takes_every_summary_and_job() {
        for forget in [
            json!({"op":"forget_all","person":MAI}),
            json!({"op":"forget_person","person":MAI}),
            json!({"op":"forget_all","person":null}),
        ] {
            let mut s = Scratch::new("everything");
            let (items, _) = s.mai();
            assert_eq!(s.summed(MAI, false, GOOD, &items)["accepted"], 1);
            s.prepare(MAI, false);
            s.ask(forget.clone(), NOW + 40);
            let left: u64 = s
                .1
                .db
                .query_row(
                    "SELECT (SELECT count(*) FROM summaries)+(SELECT count(*) FROM summary_jobs)",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(left, 0, "{forget}");
        }
    }

    #[test]
    fn an_item_closing_leaves_its_sources_and_the_summary_stays() {
        let mut s = Scratch::new("closing");
        let until = Day::at(NOW + 2 * DAY_MS, &crate::store::LocalTime::Offset(0))
            .unwrap()
            .to_string();
        let (plan, _) = s.day(MAI, 1, &["My sister Lan visits on Thursday."], |ids| {
            json!({"ahead":[{"what":"plan","text":"Sister Lan visits on Thursday.","until":until,"cites":[ids[0]]}]})
        });
        assert_eq!(
            s.summed(MAI, false, "Sister Lan visits on Thursday.", &plan)["accepted"],
            1
        );
        s.ask(json!({"op":"status","person":MAI}), NOW + DAY_MS);
        assert_eq!(s.summary(MAI)["text"], "Sister Lan visits on Thursday.");
        s.ask(json!({"op":"status","person":MAI}), NOW + 5 * DAY_MS);
        // The plan closed: an expiry, not a forget, so the summary stays
        // and rests on nothing gone.
        assert_eq!(s.summary(MAI)["text"], "Sister Lan visits on Thursday.");
        let rids: String =
            s.1.db
                .query_row("SELECT rids FROM summaries WHERE person=?", [MAI], |r| {
                    r.get(0)
                })
                .unwrap();
        assert_eq!(rids, "[]");
    }

    /// 180 nights, one episode a night, each night's summary rewritten:
    /// past the 90-day fade a summary still stands, resting only on live
    /// rows, and a forget of an item it rests on still takes it.
    #[test]
    fn a_summary_outlives_ninety_day_expiry_and_a_forget_still_takes_it() {
        let mut s = Scratch::new("long");
        let person = Person::new(MAI).unwrap();
        let mut last_lines = vec![];
        for night in 0..180u64 {
            let at = NOW + night * DAY_MS;
            let lines: Vec<u64> = [
                format!("Night {night}: I read a chapter of my history book."),
                format!("Night {night}: then I watered the garden."),
            ]
            .iter()
            .enumerate()
            .map(|(n, heard)| {
                s.1.append(&person, at + 4 * 3_600_000 + n as u64, heard, "Nice.", &[])
                    .unwrap()
            })
            .collect();
            let day = Day::at(at, &crate::store::LocalTime::Offset(0))
                .unwrap()
                .to_string();
            let input = s.ask(
                json!({"op":"nightly_prepare","person":MAI,"day":day}),
                at + 25 * 3_600_000,
            );
            let got = s.ask(
                json!({"op":"nightly_apply","person":MAI,"job":input["input"]["job"],
                    "proposal":{"episodes":[{"first":lines[0],"last":lines[1],
                    "topic":"evening reading","gist":"Read a chapter of a history book, then watered the garden."}]}}),
                at + 25 * 3_600_000,
            );
            assert_eq!(got["reasons"], json!({}), "night {night}: {got}");
            let input = s.ask(
                json!({"op":"summary_prepare","person":MAI,"owner":false}),
                at + 26 * 3_600_000,
            );
            let cite = input["input"]["items"][0]["id"].clone();
            let got = s.ask(
                json!({"op":"summary_apply","person":MAI,"job":input["input"]["job"],
                    "proposal":{"summary":{"text":"Mai reads a chapter of a history book in the evening, then waters the garden.","cites":[cite]}}}),
                at + 26 * 3_600_000,
            );
            assert_eq!(got["accepted"], 1, "night {night}: {got}");
            s.ask(json!({"op":"status","person":MAI}), at + 27 * 3_600_000);
            last_lines = lines;
        }
        let end = NOW + 179 * DAY_MS + 28 * 3_600_000;
        assert!(
            s.ask(json!({"op":"summary","person":MAI}), end)["summary"]["text"].is_string(),
            "a current summary after 180 nights"
        );
        let (episodes, rids, dead): (u64, u64, u64) = s
            .1
            .db
            .query_row(
                "SELECT (SELECT count(*) FROM nightly_items WHERE kind='episode'),json_array_length(rids),(SELECT count(*) FROM json_each(rids) j WHERE j.value NOT IN (SELECT rid FROM entries)) FROM summaries WHERE person=?",
                [MAI],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert!(episodes < 180, "the fade ran: {episodes} episodes left");
        assert!(rids <= episodes, "{rids} rids, {episodes} episodes");
        assert_eq!(dead, 0, "no rid of a row gone");
        // The newest episode's line forgotten: the summary goes with it.
        s.ask(
            json!({"op":"forget","person":MAI,"id":last_lines[0]}),
            end + 1,
        );
        assert_eq!(
            s.ask(json!({"op":"summary","person":MAI}), end + 2)["summary"],
            Value::Null
        );
    }

    #[test]
    fn a_summary_is_each_persons_own_never_the_rooms_nor_searched_or_in_the_note() {
        let mut s = Scratch::new("own");
        let (items, _) = s.mai();
        assert_eq!(s.summed(MAI, true, GOOD, &items)["accepted"], 1);
        // Lan has none, and her job never has Mai's items.
        s.day(LAN, 1, &["I play jazz piano on Fridays."], |ids| {
            json!({"facts":[{"kind":"habit","claim":"Plays jazz piano on Fridays.","cites":[ids[0]]}]})
        });
        assert_eq!(s.summary(LAN), Value::Null);
        let theirs = s.prepare(LAN, false).to_string();
        assert!(
            theirs.contains("jazz") && !theirs.contains("library"),
            "{theirs}"
        );
        assert_eq!(theirs.matches("\"previous\":null").count(), 1);
        // Mai's job cannot be applied as Lan's.
        let job = s.prepare(MAI, false)["input"]["job"].clone();
        assert_eq!(s.apply(LAN, &job, json!({}))["error"], "stale");
        // The room, a rules scope, an unknown speaker: none of the three.
        for person in [json!(null), json!("everyone"), json!("r-0123456789abcdef")] {
            for mut request in [
                json!({"op":"summary_prepare","owner":true}),
                json!({"op":"summary_apply","job":"s1","proposal":{}}),
                json!({"op":"summary"}),
                json!({"op":"about_me"}),
            ] {
                if !person.is_null() {
                    request["person"] = person.clone();
                }
                assert_eq!(s.ask(request, NOW + 50)["error"], "bad_person");
            }
        }
        // Never searched, nor in the session note unless asked
        // (`the_note_holds_the_persons_own_summary_first_only_when_asked`).
        let found = s.ask(
            json!({"op":"search","person":MAI,"query":"pottery class","limit":20}),
            NOW + 60,
        );
        assert!(!found.to_string().contains(GOOD), "{found}");
        let opened = s.ask(
            json!({"op":"session_open","person":MAI,"session":"s1"}),
            NOW + 70,
        );
        assert!(!opened.to_string().contains(GOOD), "{opened}");
    }

    /// A rich session note's text for `who` (`session` new), with
    /// `nightly_summary` when `nightly`, and its cap when `max_bytes`.
    fn rich_note(
        s: &mut Scratch,
        who: Value,
        session: &str,
        nightly: bool,
        max_bytes: Option<u64>,
    ) -> String {
        let mut open = json!({"op":"session_open","session":session,"rich":true});
        if !who.is_null() {
            open["person"] = who;
        }
        if nightly {
            open["nightly_summary"] = json!(true);
        }
        if let Some(most) = max_bytes {
            open["max_bytes"] = json!(most);
        }
        let opened = s.ask(open, NOW + 70);
        assert_eq!(opened["ok"], true, "{opened}");
        opened["snapshot"]["note"].as_str().unwrap().to_owned()
    }

    /// `LAMP_MEMORY_NOTE_NIGHTLY_SUMMARY`: on, a known person's rich note
    /// holds their own summary first, as `"about"`; off, the note is the
    /// same bytes as with no summary at all. Never the room's, never
    /// another person's.
    #[test]
    fn the_note_holds_the_persons_own_summary_first_only_when_asked() {
        let mut s = Scratch::new("note");
        let (items, _) = s.mai();
        let before = rich_note(&mut s, json!(MAI), "before", false, None);
        assert_eq!(
            rich_note(&mut s, json!(MAI), "none-yet", true, None),
            before
        );
        assert_eq!(s.summed(MAI, true, GOOD, &items)["accepted"], 1);
        // Off: as before, byte for byte.
        let off = rich_note(&mut s, json!(MAI), "off", false, None);
        assert_eq!(off, before);
        assert!(!off.contains(GOOD));
        // On: theirs, the note's first field.
        let on = rich_note(&mut s, json!(MAI), "on", true, None);
        assert!(
            on.starts_with(&format!("{{\"about\":{}", json!(GOOD))),
            "{on}"
        );
        // Lan's note holds her own, never Mai's; the room's neither.
        let (jazz, _) = s.day(LAN, 1, &["I play jazz piano on Fridays."], |ids| {
            json!({"facts":[{"kind":"habit","claim":"Plays jazz piano on Fridays.","cites":[ids[0]]}]})
        });
        let hers = "Plays jazz piano on Fridays.";
        assert_eq!(s.summed(LAN, false, hers, &jazz)["accepted"], 1);
        let lan = rich_note(&mut s, json!(LAN), "lan", true, None);
        assert!(
            lan.starts_with(&format!("{{\"about\":{}", json!(hers))),
            "{lan}"
        );
        assert!(!lan.contains("library"), "{lan}");
        let room = rich_note(&mut s, json!(null), "room", true, None);
        assert!(
            !room.contains("about") && !room.contains("library") && !room.contains("jazz"),
            "{room}"
        );
        // Past the summary's room (half a 150-byte cap), it is left out.
        let small = rich_note(&mut s, json!(MAI), "small", true, Some(150));
        assert!(!small.contains(GOOD), "{small}");
    }

    /// A forget of anything under the summary takes it from the next note
    /// too, and the open note is invalidated.
    #[test]
    fn a_forget_takes_the_summary_from_the_note() {
        let mut s = Scratch::new("note-forget");
        let (items, lines) = s.mai();
        assert_eq!(s.summed(MAI, true, GOOD, &items)["accepted"], 1);
        assert!(rich_note(&mut s, json!(MAI), "first", true, None).contains(GOOD));
        s.ask(json!({"op":"forget","person":MAI,"id":lines[2]}), NOW + 40);
        let reopened = s.ask(
            json!({"op":"session_open","person":MAI,"session":"first","rich":true,"nightly_summary":true}),
            NOW + 50,
        );
        assert_eq!(reopened["snapshot"]["invalidated"], true, "{reopened}");
        assert!(!reopened.to_string().contains(GOOD), "{reopened}");
        let next = rich_note(&mut s, json!(MAI), "next", true, None);
        assert!(
            !next.contains("about") && !next.contains("pottery"),
            "{next}"
        );
    }

    #[test]
    fn what_is_given_is_bounded_profile_lines_first() {
        let mut s = Scratch::new("bounds");
        for day in 1..=3u64 {
            s.day(
                MAI,
                day,
                &(0..30)
                    .map(|n| format!("On day {day} I did thing {n}, a long line so the input grows."))
                    .collect::<Vec<_>>()
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
                |ids| {
                    json!({"facts":ids.iter().enumerate().map(|(n, id)| json!({"kind":"other","claim":format!("Did thing {n} on day {day}, a long description so the input grows fast {id}."),"cites":[id]})).collect::<Vec<_>>()})
                },
            );
        }
        let input = s.prepare(MAI, true);
        let items = input["input"]["items"].as_array().unwrap();
        assert_eq!(items.len(), SUMMARY_ITEMS);
        assert!(input["input"].to_string().len() <= SUMMARY_INPUT_BYTES);
        // The newest first: day 1's.
        assert_eq!(items[0]["day"], "2026-10-12", "{}", items[0]);
    }

    #[test]
    fn feelings_are_given_only_when_sent() {
        let mut s = Scratch::new("feelings");
        let person = Person::new(MAI).unwrap();
        let line =
            s.1.append(
                &person,
                NOW - DAY_MS + 3_600_000,
                "I feel nervous about the new job.",
                "Nice.",
                &[],
            )
            .unwrap();
        let input = s.ask(
            json!({"op":"nightly_prepare","person":MAI,"day":"2026-10-12"}),
            NOW,
        );
        let got = s.ask(
            json!({"op":"nightly_apply","person":MAI,"job":input["input"]["job"],"feelings":true,
                "proposal":{"feelings":[{"text":"Nervous about the new job.","cites":[line]}],
                "facts":[{"kind":"work","claim":"Has a new job.","cites":[line]}]}}),
            NOW,
        );
        assert_eq!(got["reasons"], json!({}), "{got}");
        let off = s.prepare(MAI, false).to_string();
        assert!(!off.contains("\"kind\":\"feeling\""), "{off}");
        let on = s
            .ask(
                json!({"op":"summary_prepare","person":MAI,"feelings":true}),
                NOW + 10,
            )
            .to_string();
        assert!(on.contains("\"kind\":\"feeling\""), "{on}");
    }

    /// `LAMP_MEMORY_ABOUT_ME_MORE` (#9388): 24 lines, newest first, whose
    /// first six are the six without it; off, six.
    #[test]
    fn about_me_more_answers_twenty_four_lines_the_first_six_as_before() {
        let mut s = Scratch::new("about-me-more");
        let (items, _) = s.mai();
        assert_eq!(s.summed(MAI, false, GOOD, &items)["accepted"], 1);
        s.ask(
            json!({"op":"remember","person":LAN,"at_unix_ms":NOW+40,"text":"Lan likes green tea."}),
            NOW + 40,
        );
        s.ask(
            json!({"op":"remember","at_unix_ms":NOW+40,"text":"The room's spare key is in the drawer."}),
            NOW + 40,
        );
        for n in 0..30 {
            let kept = s.ask(
                json!({"op":"remember","person":MAI,"at_unix_ms":NOW+n,"text":format!("Mai kept thing {n}.")}),
                NOW + 40,
            );
            assert_eq!(kept["ok"], true, "{kept}");
        }
        let texts = |s: &mut Scratch| -> Vec<String> {
            let got = s.ask(json!({"op":"about_me","person":MAI}), NOW + 50);
            got["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e["text"].as_str().unwrap().to_owned())
                .collect()
        };
        let off = texts(&mut s);
        assert_eq!(off.len(), ABOUT_ME_LINES, "{off:?}");
        s.1.enable_about_me_more();
        let on = texts(&mut s);
        assert_eq!(on.len(), ABOUT_ME_MORE_LINES, "{on:?}");
        assert_eq!(on[..ABOUT_ME_LINES], off[..]);
        assert_eq!(on[0], "Mai kept thing 29.");
        // The 16th newest: past twelve, where the 1208k dump found a
        // person's first-told lines.
        assert_eq!(on[15], "Mai kept thing 14.");
        assert_eq!(on[23], "Mai kept thing 6.");
        // Still only theirs at 24: never Lan's or the room's.
        assert!(
            on.iter().all(|line| line.starts_with("Mai kept thing")),
            "{on:?}"
        );
        // Exactly `on`, as every lamp-memory switch.
        assert!(about_me_more_set(Some("on")));
        for value in [Some("On"), Some("1"), Some(""), Some("on "), None] {
            assert!(!about_me_more_set(value), "{value:?}");
        }
    }

    #[test]
    fn about_me_gives_the_persons_own_summary_and_newest_lines_only() {
        let mut s = Scratch::new("about-me");
        let (items, _) = s.mai();
        assert_eq!(s.summed(MAI, false, GOOD, &items)["accepted"], 1);
        for n in 0..8 {
            let kept = s.ask(
                json!({"op":"remember","person":MAI,"at_unix_ms":NOW+n,"text":format!("Mai kept thing {n}.")}),
                NOW + 40,
            );
            assert_eq!(kept["ok"], true, "{kept}");
        }
        s.ask(
            json!({"op":"remember","person":LAN,"at_unix_ms":NOW+9,"text":"Lan likes green tea."}),
            NOW + 40,
        );
        s.ask(
            json!({"op":"remember","at_unix_ms":NOW+9,"text":"The room's spare key is in the drawer."}),
            NOW + 40,
        );
        let got = s.ask(json!({"op":"about_me","person":MAI}), NOW + 50);
        assert_eq!(got["summary"]["text"], GOOD, "{got}");
        let texts: Vec<&str> = got["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["text"].as_str().unwrap())
            .collect();
        // Newest first, at most six, none of Lan's or the room's.
        assert_eq!(texts.len(), ABOUT_ME_LINES, "{got}");
        assert_eq!(texts[0], "Mai kept thing 7.");
        assert_eq!(texts[5], "Mai kept thing 2.");
        assert!(!got.to_string().contains("Lan likes") && !got.to_string().contains("spare key"));
        // Lan has no summary; the room is refused (`nightly::known`, through
        // `summary`; a rules scope and an unknown speaker are refused beside
        // `summary`'s in `a_summary_is_each_persons_own_never_the_rooms_nor_searched_or_in_the_note`).
        let lan = s.ask(json!({"op":"about_me","person":LAN}), NOW + 50);
        assert_eq!(lan["summary"], Value::Null, "{lan}");
        assert_eq!(lan["entries"][0]["text"], "Lan likes green tea.");
        let room = s.ask(json!({"op":"about_me"}), NOW + 50);
        assert_eq!(room["ok"], false, "{room}");
    }

    /// #9916 pre-review: `about_me`'s lines are kept things and preference
    /// and profile observations, each with its kind, and an observation
    /// with its category (the voice tells those without when they were
    /// said); never another category, an inactive line or an app's fact.
    #[test]
    fn about_me_gives_only_kept_preference_and_profile_lines_with_their_kind() {
        let mut s = Scratch::new("about-me-kinds");
        for n in 0..6 {
            let kept = s.ask(
                json!({"op":"remember","person":MAI,"at_unix_ms":NOW+n,"text":format!("Mai line {n}.")}),
                NOW + 40,
            );
            assert_eq!(kept["ok"], true, "{kept}");
        }
        let set = |s: &mut Scratch, n: u64, sql: &str| {
            let text = format!("Mai line {n}.");
            s.1.db
                .execute(&format!("UPDATE entries SET {sql} WHERE text=?1"), [&text])
                .unwrap();
        };
        set(&mut s, 5, "kind='observation',category='preference'");
        set(&mut s, 4, "kind='observation',category='profile'");
        set(&mut s, 3, "kind='observation',category='feeling'");
        set(&mut s, 2, "active=0");
        s.1.db
            .execute(
                "INSERT INTO app_facts(rid,source,kept_day) SELECT rid,'app','2026-10-13' FROM entries WHERE text='Mai line 1.'",
                [],
            )
            .unwrap();
        let got = s.ask(json!({"op":"about_me","person":MAI}), NOW + 50);
        let lines: Vec<(&str, &str, Option<&str>)> = got["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                (
                    e["text"].as_str().unwrap(),
                    e["kind"].as_str().unwrap(),
                    e["category"].as_str(),
                )
            })
            .collect();
        assert_eq!(
            lines,
            [
                ("Mai line 5.", "observation", Some("preference")),
                ("Mai line 4.", "observation", Some("profile")),
                ("Mai line 0.", "kept", None)
            ],
            "{got}"
        );
        // A kept thing has no category key at all.
        assert!(got["entries"][2].get("category").is_none(), "{got}");
    }

    /// `LAMP_MEMORY_ABOUT_ME_THREADS` (#9774): off, no thread line; on, the
    /// person's own thread lines after the others, newest first, at most
    /// [`ABOUT_ME_THREAD_LINES`], never another person's, an inactive one or
    /// an app's fact.
    #[test]
    fn about_me_threads_adds_the_persons_newest_thread_lines_after_the_others() {
        let mut s = Scratch::new("about-me-threads");
        for (person, text, at) in [
            (MAI, "Mai kept thing.".to_owned(), NOW + 30),
            (LAN, "Lan thread.".to_owned(), NOW + 31),
            (MAI, "Mai old thread.".to_owned(), NOW + 1),
            (MAI, "Mai gone thread.".to_owned(), NOW + 32),
            (MAI, "Mai app thread.".to_owned(), NOW + 33),
            // Newer than the kept thing: still told after it, never by time.
            (MAI, "Mai new thread.".to_owned(), NOW + 35),
        ]
        .into_iter()
        .chain((0..14).map(|n| (MAI, format!("Mai thread {n}."), NOW + 10 + n)))
        {
            let kept = s.ask(
                json!({"op":"remember","person":person,"at_unix_ms":at,"text":text}),
                NOW + 40,
            );
            assert_eq!(kept["ok"], true, "{kept}");
        }
        s.1.db
            .execute(
                "UPDATE entries SET kind='observation',category='thread' WHERE text LIKE '% thread%'",
                [],
            )
            .unwrap();
        s.1.db
            .execute(
                "UPDATE entries SET active=0 WHERE text='Mai gone thread.'",
                [],
            )
            .unwrap();
        s.1.db
            .execute(
                "INSERT INTO app_facts(rid,source,kept_day) SELECT rid,'app','2026-10-13' FROM entries WHERE text='Mai app thread.'",
                [],
            )
            .unwrap();
        let texts = |s: &mut Scratch| -> Vec<String> {
            let got = s.ask(json!({"op":"about_me","person":MAI}), NOW + 50);
            got["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e["text"].as_str().unwrap().to_owned())
                .collect()
        };
        assert_eq!(texts(&mut s), ["Mai kept thing."]);
        s.1.enable_about_me_threads();
        let on = texts(&mut s);
        assert_eq!(on.len(), 1 + ABOUT_ME_THREAD_LINES, "{on:?}");
        assert_eq!(on[0], "Mai kept thing.");
        assert_eq!(on[1], "Mai new thread.");
        assert_eq!(on[2], "Mai thread 13.");
        assert_eq!(on[ABOUT_ME_THREAD_LINES], "Mai thread 3.");
    }

    /// #9774 (the voice's recall pages): `run` 1 answers each kind's next
    /// run alone (the kept things' 25th to 30th newest, the threads' 13th to
    /// 24th), with no summary, never run 0's lines again, so an answer never
    /// grows with the run; `more` while any kind has a line past the run;
    /// past the person's lines, nothing and no more. A run left out is
    /// run 0, as before.
    #[test]
    fn about_me_run_one_answers_each_kinds_next_run_alone() {
        let mut s = Scratch::new("about-me-runs");
        for n in 0..30 {
            let kept = s.ask(
                json!({"op":"remember","person":MAI,"at_unix_ms":NOW+n,"text":format!("Mai kept thing {n}.")}),
                NOW + 40,
            );
            assert_eq!(kept["ok"], true, "{kept}");
            let thread = s.ask(
                json!({"op":"remember","person":MAI,"at_unix_ms":NOW+n,"text":format!("Mai thread {n}.")}),
                NOW + 40,
            );
            assert_eq!(thread["ok"], true, "{thread}");
        }
        s.1.db
            .execute(
                "UPDATE entries SET kind='observation',category='thread' WHERE text LIKE 'Mai thread%'",
                [],
            )
            .unwrap();
        s.1.enable_about_me_more();
        s.1.enable_about_me_threads();
        let ask = |s: &mut Scratch, request: Value| s.ask(request, NOW + 50);
        let texts = |got: &Value| -> Vec<String> {
            got["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e["text"].as_str().unwrap().to_owned())
                .collect()
        };
        let zero = ask(&mut s, json!({"op":"about_me","person":MAI}));
        assert_eq!(
            zero,
            ask(&mut s, json!({"op":"about_me","person":MAI,"run":0}))
        );
        assert_eq!(zero["more"], true);
        assert_eq!(
            texts(&zero).len(),
            ABOUT_ME_MORE_LINES + ABOUT_ME_THREAD_LINES
        );
        let one = ask(&mut s, json!({"op":"about_me","person":MAI,"run":1}));
        assert!(one["summary"].is_null(), "{one}");
        let next = texts(&one);
        assert_eq!(next.len(), 6 + ABOUT_ME_THREAD_LINES, "{next:?}");
        assert_eq!(next[0], "Mai kept thing 5.");
        assert_eq!(next[5], "Mai kept thing 0.");
        assert_eq!(next[6], "Mai thread 17.");
        assert_eq!(next[17], "Mai thread 6.");
        assert!(
            one["entries"]
                .as_array()
                .unwrap()
                .iter()
                .all(|e| e["run"] == 1)
        );
        assert_eq!(one["more"], true, "threads 0 to 5 are left");
        let two = ask(&mut s, json!({"op":"about_me","person":MAI,"run":2}));
        assert_eq!(texts(&two).len(), 6);
        assert_eq!(two["more"], false);
        // Past the person's lines: nothing, never an error.
        let far = ask(
            &mut s,
            json!({"op":"about_me","person":MAI,"run":1_000_000}),
        );
        assert_eq!(far["entries"], json!([]));
        assert_eq!(far["more"], false);
    }

    /// `LAMP_MEMORY_ABOUT_ME_THREADS` (te1211e about-me ROW): off, no fact
    /// line; on, the person's own fact lines, kind `fact`, after the others
    /// and before the thread lines, newest first, at most
    /// [`ABOUT_ME_FACT_LINES`], never another person's, an inactive one, an
    /// app's fact, a `maybe`, a `plan`, a fact with an end day or one filed
    /// `said` whose own words are a maybe (`Strength::of`), dropped before the
    /// cap (told without a label or a when-said, it would read as settled).
    #[test]
    fn about_me_threads_adds_the_persons_newest_fact_lines_before_the_threads() {
        let mut s = Scratch::new("about-me-facts");
        for (person, text, at) in [
            (MAI, "Mai kept thing.".to_owned(), NOW + 40),
            (MAI, "Mai thread.".to_owned(), NOW + 41),
            (LAN, "Lan fact.".to_owned(), NOW + 42),
            (MAI, "Mai old fact.".to_owned(), NOW + 1),
            (MAI, "Mai gone fact.".to_owned(), NOW + 43),
            (MAI, "Mai app fact.".to_owned(), NOW + 44),
            (MAI, "Mai maybe fact.".to_owned(), NOW + 45),
            (MAI, "Mai plan fact.".to_owned(), NOW + 46),
            (MAI, "Mai until fact.".to_owned(), NOW + 47),
            // Filed `said` by the night, but its words are a maybe.
            (MAI, "Mai might move fact.".to_owned(), NOW + 48),
        ]
        .into_iter()
        .chain((0..26).map(|n| (MAI, format!("Mai fact {n}."), NOW + 10 + n)))
        {
            let kept = s.ask(
                json!({"op":"remember","person":person,"at_unix_ms":at,"text":text}),
                NOW + 50,
            );
            assert_eq!(kept["ok"], true, "{kept}");
        }
        s.1.db
            .execute(
                "UPDATE entries SET kind='observation',category='fact' WHERE text LIKE '% fact%'",
                [],
            )
            .unwrap();
        s.1.db
            .execute(
                "INSERT INTO nightly_items(rid,person,kind,night,expires,detail) SELECT rid,person,'fact','2026-10-13',CASE WHEN text LIKE '%plan%' OR text LIKE '%until%' THEN '2026-10-27' END,CASE WHEN text LIKE '%maybe%' THEN '{\"strength\":\"maybe\"}' WHEN text LIKE '%plan%' THEN '{\"strength\":\"plan\"}' ELSE '{\"strength\":\"said\"}' END FROM entries WHERE category='fact'",
                [],
            )
            .unwrap();
        s.1.db
            .execute(
                "UPDATE entries SET kind='observation',category='thread' WHERE text='Mai thread.'",
                [],
            )
            .unwrap();
        s.1.db
            .execute(
                "UPDATE entries SET active=0 WHERE text='Mai gone fact.'",
                [],
            )
            .unwrap();
        s.1.db
            .execute(
                "INSERT INTO app_facts(rid,source,kept_day) SELECT rid,'app','2026-10-13' FROM entries WHERE text='Mai app fact.'",
                [],
            )
            .unwrap();
        let lines = |s: &mut Scratch| -> Vec<(String, String)> {
            let got = s.ask(json!({"op":"about_me","person":MAI}), NOW + 60);
            got["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| {
                    (
                        e["text"].as_str().unwrap().to_owned(),
                        e["kind"].as_str().unwrap().to_owned(),
                    )
                })
                .collect()
        };
        let off = lines(&mut s);
        assert_eq!(off, [("Mai kept thing.".to_owned(), "kept".to_owned())]);
        s.1.enable_about_me_threads();
        let on = lines(&mut s);
        assert_eq!(on.len(), 1 + ABOUT_ME_FACT_LINES + 1, "{on:?}");
        assert_eq!(on[0], off[0]);
        for unsaid in [
            "Mai maybe fact.",
            "Mai plan fact.",
            "Mai until fact.",
            "Mai might move fact.",
        ] {
            assert!(
                on.iter().all(|(text, _)| text != unsaid),
                "{unsaid}: {on:?}"
            );
        }
        assert_eq!(on[1], ("Mai fact 25.".to_owned(), "fact".to_owned()));
        assert_eq!(
            on[ABOUT_ME_FACT_LINES],
            ("Mai fact 2.".to_owned(), "fact".to_owned())
        );
        assert_eq!(
            on[1 + ABOUT_ME_FACT_LINES],
            ("Mai thread.".to_owned(), "observation".to_owned())
        );
    }
}
