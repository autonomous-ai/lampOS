//! Opt-in requests, plus the unchanged legacy response shapes. Model payloads
//! are data for an offline caller; no request here invokes inference.
use crate::{
    days::{AgentAsk, Days, Error, Result, Wider},
    protocol::{self, Request, Response, Who},
    store::{Ask, Day, Entry, Person},
    strength::Strength,
    tidy,
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Extra {
    AppendLinked {
        #[serde(default)]
        person: Who,
        at_unix_ms: u64,
        #[serde(default)]
        heard: String,
        #[serde(default)]
        said: String,
        source_ids: Vec<u64>,
        /// Rules of the person's own rules scope the answer may have
        /// followed (#813): forgetting one removes this exchange.
        #[serde(default)]
        rule_ids: Vec<u64>,
        /// #2849: on a room line only, the one known person seen saying it
        /// (`Days::append_ruled_by`).
        #[serde(default)]
        speaker: Option<String>,
        /// On a room line only, the one known person whose keep the line
        /// was (the voice's `PAI_PERSON_SCOPE_ONE_FACE`), and the kept
        /// things of theirs it cites, `keeper_ids` (`Days::append_keeper`):
        /// their forget of one reaches this line.
        #[serde(default)]
        keeper: Option<String>,
        #[serde(default)]
        keeper_ids: Vec<u64>,
        /// #10672: `agent_task` ([`pai_msgs::known::AGENT_TASK`]) on the
        /// lamp's news of work handed to the person's agent, so the night
        /// reads it in a known person's own scope; any other value is
        /// `bad_request`. Absent, as before.
        #[serde(default)]
        category: Option<String>,
        /// With `category`, one for each task the news tells: the task as
        /// the lamp named it ("<agent>: <task>"), `handoff_id`, their
        /// exchange they asked it in, and `state`, how the task engine says
        /// it ended (1 to 32 of `a-z`, `-`, `_`). The night is given each
        /// hand-off's own words and that state, never the news line. At
        /// least one with `category`, at most 8, none without it. #10738:
        /// each may say which agent did it, `engine` (a word as `state`),
        /// and how it can be asked again: `machine` and `agent_id` for a
        /// Harness hand-off to a computer, `engine_session` for the
        /// engine's own resume id (each at most 128 printable ASCII
        /// characters, no space); absent or '' when not known.
        #[serde(default)]
        asks: Vec<AgentAsk>,
    },
    /// #2849 (the first builder's yes, 23 Oct 09:37): the room's lines
    /// `speaker` said, and what was made only from them, removed
    /// (`Days::forget_said`). The room's alone.
    ForgetSaid {
        #[serde(default)]
        person: Who,
        speaker: String,
    },
    Search {
        #[serde(default)]
        person: Who,
        query: String,
        #[serde(default)]
        day: Option<String>,
        #[serde(default)]
        limit: Option<u64>,
        #[serde(default)]
        max_bytes: Option<u64>,
        #[serde(default)]
        history: bool,
        #[serde(default)]
        day_from: Option<String>,
        #[serde(default)]
        day_to: Option<String>,
        #[serde(default)]
        recall_v2: bool,
        /// With `newer_first`, a later correction goes
        /// before what it corrects, which says `"earlier":true`
        /// (`Wider::newer_first`). Without it, as before.
        #[serde(default)]
        newer_first: bool,
        /// `PAI_MEMORY_STRENGTH` (the memory owner's Tiers-ideas plan, 3
        /// Nov, P2): each entry whose own words are a plan or a maybe says
        /// so in `strength` ([`Strength`]). Absent, as before.
        #[serde(default)]
        strength: bool,
        /// Nightly pass B: the answer also has the person's matching
        /// nightly items (`Days::nightly_find`). Absent, as before.
        #[serde(default)]
        nightly: bool,
        /// The voice's the stemmed recall (#9390 F2): stemmed words,
        /// then a prefix fallback (`Wider::stem`). Absent, as before.
        #[serde(default)]
        stem: bool,
        /// The conversation going on, never found (`Wider::not_ids`).
        #[serde(default)]
        not_ids: Vec<u64>,
        /// #8639 (the voice's `PAI_MEMORY_GUEST_MARKED`): only what a
        /// guest said, in the room's scope (`Wider::guest`). Absent, as
        /// before.
        #[serde(default)]
        guest: bool,
        /// #9706: a day whose lines share no word gives them
        /// (`Wider::day_lines`). Absent, as before. No voice sends it since
        /// #10529 group 4; accepted so an older voice is not refused.
        #[serde(default)]
        day_lines: bool,
        /// #9959: a day or span with no words gives lines spread across
        /// it (`Wider::spread`). Absent, as before.
        #[serde(default)]
        spread: bool,
        /// #9681: a recall's search, ranked by keyword, meaning and names
        /// together when the memory fuses recall (`Wider::fused`).
        /// A turn's hits send it only with the voice's
        /// `PAI_MEMORY_HITS_MEANING`, and `meaning_within_ms` beside it.
        /// Absent, as before.
        #[serde(default)]
        fused: bool,
        /// With `fused`, a turn's hits: the most ms its meaning search is
        /// waited on (`Wider::meaning_within`). Absent, waited on whole.
        #[serde(default)]
        meaning_within_ms: Option<u64>,
        /// With `fused`, the voice's the sentence meaning question:
        /// the meaning search's question in place of `query` (the line
        /// heard past the lamp's name; `Wider::meaning_query`). Keywords and names still read `query`.
        /// Absent or blank, `query` as before.
        #[serde(default)]
        meaning_query: Option<String>,
        /// #9390 (the voice sends it on every recall and its own told
        /// search): a role the query names
        /// ("brother") also asks for the name the person gave it ("my
        /// brother Soren", `Wider::alias`). A `search` with it also answers
        /// those names as `aliases` (the voice's the role-name alias
        /// reads them; always present with `alias`, `[]` when none; read
        /// once for the query, for the search and its answer alike; each
        /// `also` word reads them again for itself). Absent, as before, no
        /// `aliases`, and the names never read.
        #[serde(default)]
        alias: bool,
        /// With `fused`, the voice's the told lines by meaning (#9388): an
        /// entry the fused search found only by meaning, not by its
        /// keywords, says `"meant":true`. Absent, as before.
        #[serde(default)]
        meant: bool,
        /// #9773 (the voice's the recall's other words): other words for
        /// the query, each searched alike and merged into one list
        /// (`Days::search_wider_more`), every non-empty one (#10529: no
        /// count; the request line's own bound, [`protocol::MOST_LINE_BYTES`],
        /// bounds them). Absent or empty, as before.
        #[serde(default)]
        also: Vec<String>,
        /// The voice's the told next lines: each exchange found also
        /// says the same person's next exchange said within this many ms
        /// after it (`next`, [`Days::next_said`]). Absent, as before.
        #[serde(default)]
        follow_ms: Option<u64>,
        /// The voice's the told next lines too: each exchange found
        /// also says its newest later change (`changed_by`,
        /// [`Days::changed_by`]). Absent, as before.
        #[serde(default)]
        changes: bool,
    },
    /// The legacy `recall` with any of #2176's fields: a span of days
    /// (`day_from`, `day_to`) or `recall_v2`. Without them a recall is the
    /// legacy request, answered as it always was.
    Recall {
        #[serde(default)]
        person: Who,
        #[serde(default)]
        query: Option<String>,
        #[serde(default)]
        day: Option<String>,
        #[serde(default)]
        limit: Option<u64>,
        #[serde(default)]
        max_bytes: Option<u64>,
        #[serde(default)]
        day_from: Option<String>,
        #[serde(default)]
        day_to: Option<String>,
        #[serde(default)]
        recall_v2: bool,
        /// With `newer_first`, a later correction goes
        /// before what it corrects, which says `"earlier":true`
        /// (`Wider::newer_first`). Without it, as before.
        #[serde(default)]
        newer_first: bool,
        /// `PAI_MEMORY_STRENGTH` (the memory owner's Tiers-ideas plan, 3
        /// Nov, P2): each entry whose own words are a plan or a maybe says
        /// so in `strength` ([`Strength`]). Absent, as before.
        #[serde(default)]
        strength: bool,
        /// Nightly pass B, as `search`'s.
        #[serde(default)]
        nightly: bool,
        /// As `search`'s.
        #[serde(default)]
        stem: bool,
        /// As `search`'s.
        #[serde(default)]
        not_ids: Vec<u64>,
        /// #8639: only what a guest said, as `search`'s.
        #[serde(default)]
        guest: bool,
        /// As `search`'s.
        #[serde(default)]
        day_lines: bool,
        /// As `search`'s.
        #[serde(default)]
        spread: bool,
        /// As `search`'s, but a recall answers no `aliases`.
        #[serde(default)]
        alias: bool,
    },
    Forget {
        #[serde(default)]
        person: Who,
        id: u64,
        /// The selective rule ([`Days::forget_linked`]). Absent, a forget is
        /// as before it, so an older voice's forget is unchanged.
        #[serde(default)]
        selective: bool,
    },
    SessionOpen {
        #[serde(default)]
        person: Who,
        session: String,
        #[serde(default)]
        max_bytes: Option<u64>,
        /// The voice's `PAI_MEMORY_PROFILE` (the memory owner's
        /// Tiers-ideas plan, 3 Nov): preferences and kept facts are given
        /// their band of the note first (`Days::session_open_with`).
        /// Without it, as before.
        #[serde(default)]
        profile: bool,
        /// `PAI_MEMORY_STRENGTH`: the note's facts say `strength` as
        /// search's entries do ([`labelled_note`]). Absent, as before.
        #[serde(default)]
        strength: bool,
        /// The voice's `PAI_MEMORY_ROLE` (the memory owner's design, 6
        /// Nov): the answer also says the person's role, `"role"`, a name
        /// or null (`Days::role`), so it is read with the note it opens, never
        /// on its own. The room's is always null. Absent, as before.
        #[serde(default)]
        role: bool,
        /// The voice's `PAI_MEMORY_NOTE_RICH` (#9389, off unless set, on
        /// in the product): a known person's note is up to `max_bytes` (default
        /// `RICH_NOTE_BYTES`, at most `RICH_NOTE_MOST`) with their summary,
        /// and every note's facts are ranked (`Days::session_open_rich`).
        /// Absent, as before; an older memory refuses the field.
        #[serde(default)]
        rich: bool,
        /// The voice's the habits note (#9425, off unless set): a
        /// the owner's own note (the voice asks only on the owner's open)
        /// also holds their habits, `"habits"`
        /// (`Days::session_open_habits`). Absent, as before; an older
        /// memory refuses the field.
        #[serde(default)]
        habits: bool,
        /// The voice's `PAI_MEMORY_NOTE_NIGHTLY_SUMMARY` (#9395, a
        /// proposal off unless set): with `rich`, a known person's note
        /// also holds their own latest nightly summary, `"about"`, first
        /// (`Days::session_open_rich`). Absent, as before; an older memory
        /// refuses the field.
        #[serde(default)]
        nightly_summary: bool,
    },
    /// Legacy unfenced role set, retained only for an explicit refusal.
    RoleSet {
        #[serde(default)]
        person: Who,
        name: String,
    },
    /// Legacy unfenced role end, retained only for an explicit refusal.
    RoleEnd {
        #[serde(default)]
        person: Who,
    },
    RoleSetSession {
        person: Who,
        session: String,
        generation: u64,
        name: String,
    },
    RoleEndSession {
        person: Who,
        session: String,
        generation: u64,
    },
    SessionClose {
        #[serde(default)]
        person: Who,
        session: String,
    },
    /// #1693 (3): one open thread to ask about once (`Days::follow_up`).
    FollowUp {
        #[serde(default)]
        person: Who,
        /// #1693: an observation with an event day is asked about after
        /// it, first (`Days::follow_up_with`). Without it, as before.
        #[serde(default)]
        events: bool,
        /// #1693 (the first builder on #2602, 22 Oct 09:4x, and 13:1x for
        /// an undated one): the one given, dated or not, is marked asked by
        /// `follow_up_asked`, not when given (`Days::follow_up_until_asked`).
        /// Without it, as before.
        #[serde(default)]
        until_asked: bool,
    },
    /// #1693: the lamp asked about follow-up `id`, given with `until_asked`
    /// (`Days::follow_up_asked`).
    FollowUpAsked {
        #[serde(default)]
        person: Who,
        id: u64,
    },
    /// The voice's `PAI_MEMORY_EVENTS` (the first builder on #2602, 22 Oct
    /// 22:17): the session follow-up `id` was offered in began with a
    /// request, so the offer is taken back (`Days::follow_up_unoffered`).
    FollowUpUnoffered {
        #[serde(default)]
        person: Who,
        id: u64,
    },
    ConversationEnd {
        #[serde(default)]
        person: Who,
        conversation: String,
        source_ids: Vec<u64>,
        #[serde(default)]
        previous_ids: Vec<u64>,
        #[serde(default)]
        submit: bool,
    },
    TidyApply {
        #[serde(default)]
        person: Who,
        job: String,
        observations: Vec<tidy::Proposal>,
    },
    /// A conversation's talk note (`Days::talk_note`, #1693's
    /// long-conversation plan, step 3).
    TalkNote {
        #[serde(default)]
        person: Who,
        text: String,
        source_ids: Vec<u64>,
    },
    /// The scope's talk notes (`Days::talk_notes`), for a recall.
    TalkNotes {
        #[serde(default)]
        person: Who,
        #[serde(default)]
        query: Option<String>,
        #[serde(default)]
        day_from: Option<String>,
        #[serde(default)]
        day_to: Option<String>,
        #[serde(default)]
        limit: Option<usize>,
        #[serde(default)]
        max_bytes: Option<usize>,
    },
    /// Nightly pass B: one known person's eligible records of a local day
    /// (`Days::nightly_prepare`).
    NightlyPrepare {
        #[serde(default)]
        person: Who,
        day: String,
        #[serde(default)]
        after_id: u64,
        /// Settle (#9682): the similar older items given too; off unless sent.
        #[serde(default)]
        settle: bool,
        /// Knowledge (#9425): the person's live patterns given too, so the
        /// apply may grow one; off unless sent.
        #[serde(default)]
        knowledge: bool,
    },
    /// Nightly pass B: the model's proposal, each item checked alone
    /// (`Days::nightly_apply`). `patterns`, `feelings` and `settle` are off
    /// unless sent.
    NightlyApply {
        #[serde(default)]
        person: Who,
        job: String,
        #[serde(default)]
        proposal: Value,
        #[serde(default)]
        patterns: bool,
        #[serde(default)]
        feelings: bool,
        #[serde(default)]
        settle: bool,
    },
    /// Nightly pass B (#9396): the known persons' days within `days_back`
    /// not yet applied, ids and days only (`Days::nightly_pending`).
    NightlyPending { days_back: u32 },
    /// Weekly chapters (B2): a known person's items of a week over, from
    /// its Monday `week` (`Days::weekly_prepare`).
    WeeklyPrepare {
        #[serde(default)]
        person: Who,
        week: String,
    },
    /// Weekly chapters (B2): the model's one chapter, checked
    /// (`Days::weekly_apply`).
    WeeklyApply {
        #[serde(default)]
        person: Who,
        job: String,
        #[serde(default)]
        proposal: Value,
    },
    /// Weekly chapters (B2): a known person's chapters of a span, for a
    /// recall (`Days::chapters`).
    Chapters {
        #[serde(default)]
        person: Who,
        #[serde(default)]
        day_from: Option<String>,
        #[serde(default)]
        day_to: Option<String>,
    },
    /// Nightly summaries (#9395): a known person's previous summary and
    /// current items (`Days::summary_prepare`). `owner` and `feelings` are
    /// off unless sent.
    SummaryPrepare {
        #[serde(default)]
        person: Who,
        #[serde(default)]
        owner: bool,
        #[serde(default)]
        feelings: bool,
    },
    /// Nightly summaries (#9395): the model's one summary, checked
    /// (`Days::summary_apply`).
    SummaryApply {
        #[serde(default)]
        person: Who,
        job: String,
        #[serde(default)]
        proposal: Value,
    },
    /// Nightly summaries (#9395): a known person's current summary
    /// (`Days::summary`).
    Summary {
        #[serde(default)]
        person: Who,
    },
    /// #9774: a known person's own summary and newest kept things and
    /// preference and profile lines, then said fact lines with no end day and
    /// thread lines with `PAI_MEMORY_ABOUT_ME_THREADS` (`Days::about_me`).
    AboutMe {
        #[serde(default)]
        person: Who,
        /// #9774: the voice's recall pages read one run of each kind at a
        /// time, 0 (the default) for the newest.
        #[serde(default)]
        run: Option<usize>,
    },
    /// A forget a known person asked that may reach nothing kept (the
    /// voice's `forget {about}`): their exchanges of today said before it
    /// are not read by the night (`Days::forget_mark`, El's option 2 on
    /// #5333). Any other scope marks nothing.
    ForgetMark {
        #[serde(default)]
        person: Who,
    },
    /// The voice's `PAI_SERVICE_RECORDS` (connector records, PR 1a): one
    /// service record put, new or updated in place
    /// (`Days::service_record_put`). A known person's only.
    ServiceRecord {
        #[serde(default)]
        person: Who,
        key: String,
        service: String,
        action: String,
        status: String,
        #[serde(default)]
        reason: String,
        #[serde(default)]
        detail: Option<Value>,
        #[serde(default)]
        result_id: String,
        asked_unix_ms: u64,
        changed_unix_ms: u64,
        #[serde(default)]
        links: Vec<String>,
        #[serde(default)]
        replaced_by: String,
        /// The linked-service memory plan, slice 1: each optional, so a
        /// voice that sends none of them puts a `voice` record as before
        /// (`service_records::RecordIn`).
        #[serde(default)]
        source_kind: Option<String>,
        #[serde(default)]
        source_ref: Option<Value>,
        #[serde(default)]
        summary: Option<String>,
        #[serde(default)]
        deed_unix_ms: Option<u64>,
    },
    /// An agent's record with no person. Memory finds the owner from the task
    /// row the voice wrote (`Days::linked_record_put`). Every field is
    /// required, `source_kind` and `summary` among them; a blank summary
    /// is refused `empty`.
    LinkedRecord {
        source_kind: String,
        task: String,
        run: String,
        n: u32,
        action: String,
        status: String,
        deed_unix_ms: u64,
        summary: String,
        source_ref: Value,
    },
    /// `PAI_SERVICE_RECORDS`: a known person's records, the latest change
    /// first (`Days::service_records`); with `about` (the voice's
    /// `PAI_SERVICE_RECORDS_TOLD`, a recall's words), those its words
    /// match, the best first, whatever their age
    /// (`Days::service_records_about`).
    ServiceRecords {
        #[serde(default)]
        person: Who,
        #[serde(default)]
        limit: Option<u64>,
        #[serde(default)]
        about: Option<String>,
        /// With `about`: at most this many linked records among the
        /// `limit` (the voice's `PAI_SERVICE_RECORDS_LINKED_TOLD`). An
        /// older build refuses the field.
        #[serde(default)]
        linked_most: Option<u64>,
        /// The one record of this key, or none (the voice's
        /// `record_source`, `PAI_SERVICE_RECORDS_SOURCE`); `about` and
        /// `limit` are not read with it. An older build refuses the field.
        #[serde(default)]
        key: Option<String>,
    },
    /// `PAI_SERVICE_RECORDS`: the records about a forget's key words
    /// removed (`Days::service_records_forget`).
    ServiceRecordsForget {
        #[serde(default)]
        person: Who,
        #[serde(default)]
        about: Vec<Vec<String>>,
        /// Every row of `person`, whatever `about` says.
        #[serde(default)]
        all: bool,
    },
    /// The next page of the exchanges a forget removed that its answer had
    /// no room for (#7771, `"exchanges_more":true`), by the
    /// `exchanges_token` that answer gave: a token not kept is refused
    /// (`rest_gone`), never answered with another forget's.
    ForgotExchanges {
        #[serde(default)]
        token: Option<String>,
    },
    /// The store's epoch for the account's history ids (#7771,
    /// [`pai_msgs::history_turn_id`]).
    HistoryEpoch {},
    /// What forgets asked with `history_unsent` removed and the voice has
    /// not said done, after `after`, oldest first
    /// ([`pai_msgs::MEMORY_HISTORY_UNSENT_OP`], `crate::history_unsent`).
    HistoryUnsent {
        #[serde(default)]
        after: u64,
    },
    /// Those rows `from` to `to` let go: the voice has them on its queue
    /// ([`pai_msgs::MEMORY_HISTORY_UNSENT_DONE_OP`]).
    HistoryUnsentDone {
        #[serde(default)]
        from: u64,
        to: u64,
    },
    /// What a Store app or a paired computer told, kept as the lamp's known
    /// person's fact marked with its source (#7415,
    /// `pai_msgs::app_fact::REMEMBER_OP`, `Days::remember_app_fact`).
    RememberAppFact {
        person: String,
        source: String,
        #[serde(default)]
        name: String,
        at_unix_ms: u64,
        text: String,
    },
    /// Every fact of one source, by its mark (#7415,
    /// `pai_msgs::app_fact::FORGET_OP`, `Days::forget_app_facts`).
    ForgetAppFacts { source: String },
    /// A forget about a thing's subjects: a known person's own exchanges
    /// that have them forgotten (`Days::exchanges_forget`).
    ExchangesForget {
        #[serde(default)]
        person: Who,
        about: Vec<Vec<String>>,
    },
    /// The voice's `PAI_SERVICE_CONTACTS` (connector records, PR 1c): a
    /// known person's mail contact saved, new or replacing the address
    /// kept for that name (`Days::service_contact_put`).
    ServiceContact {
        #[serde(default)]
        person: Who,
        name: String,
        address: String,
        at_unix_ms: u64,
    },
    /// `PAI_SERVICE_CONTACTS`: a known person's contacts, or the one of
    /// `name` (`Days::service_contacts`).
    ServiceContacts {
        #[serde(default)]
        person: Who,
        #[serde(default)]
        name: Option<String>,
    },
    /// `PAI_SERVICE_CONTACTS`: the contacts about a forget's key words
    /// removed (`Days::service_contacts_forget`).
    ServiceContactsForget {
        #[serde(default)]
        person: Who,
        #[serde(default)]
        about: Vec<Vec<String>>,
        /// Every row of `person`, whatever `about` says.
        #[serde(default)]
        all: bool,
    },
    /// #2176 (5a): the room's entries become someone known's (`Days::adopt`).
    Adopt {
        #[serde(default)]
        person: Who,
        to: String,
        ids: Vec<u64>,
    },
    /// #7771: the store's epoch and each scope's last id
    /// (`crate::history_store`), for the account's history.
    HistoryIssued {},
    /// #7771: a scope's exchanges after `after`, oldest first, paged
    /// (`Days::exchanges_after`), for a save the server never took.
    ExchangesAfter {
        #[serde(default)]
        person: Who,
        after: u64,
        #[serde(default)]
        limit: Option<u64>,
    },
    /// #9388: a known person's own kept things by meaning
    /// (`Days::semantic_find`), with `PAI_MEMORY_SEMANTIC=on` only; off,
    /// an unknown op as before.
    Semantic {
        #[serde(default)]
        person: Who,
        query: String,
        #[serde(default)]
        limit: Option<u64>,
    },
}

fn one(person: Who) -> Result<Person> {
    match person {
        Who::Unsaid => Ok(Person::everyone()),
        Who::Id(id) => Person::new(&id)
            .ok_or_else(|| Error::new("bad_person", "a person ID is 1 to 32 of a-z, 0-9, _ and -")),
        Who::All => Err(Error::new(
            "bad_person",
            "only status and forget_all accept a null person",
        )),
    }
}
fn some(person: Who, unsaid_all: bool) -> Result<Option<Person>> {
    match person {
        Who::All => Ok(None),
        Who::Unsaid if unsaid_all => Ok(None),
        p => one(p).map(Some),
    }
}
fn ask<'a>(
    query: Option<&'a str>,
    day: Option<&str>,
    limit: Option<u64>,
    bytes: Option<u64>,
) -> Result<Ask<'a>> {
    let day = day
        .map(|d| {
            Day::parse(d)
                .ok_or_else(|| Error::new("bad_day", "a day is YYYY-MM-DD from 1970 through 9999"))
        })
        .transpose()?;
    Ok(Ask {
        query,
        day,
        limit: limit.unwrap_or(8).min(50) as usize,
        max_bytes: bytes.unwrap_or(4096).min(16384) as usize,
    })
}
/// The most days a span names, both ends counted (#2176): "last week" is
/// seven.
const SPAN_DAYS: u32 = 14;

/// Nightly items a `search` or `recall` with `nightly:true` gives at most.
const NIGHTLY_MOST: usize = 8;
const NIGHTLY_BYTES: usize = 4096;

/// A request's day or span, as `Days::nightly_find` takes it.
fn nightly_days(day: &Option<String>, last: Option<Day>) -> Option<(String, String)> {
    day.as_ref().map(|first| {
        (
            first.clone(),
            last.map_or_else(|| first.clone(), |last| last.to_string()),
        )
    })
}

/// The days a request names: one `day`, or a span from `day_from` to
/// `day_to`, both ends counted, oldest first and at most [`SPAN_DAYS`].
/// The ask's day is the span's first; [`Wider::last_day`] its last.
fn span(
    day: Option<String>,
    from: Option<String>,
    to: Option<String>,
) -> Result<(Option<String>, Option<Day>)> {
    let bad = || {
        Error::new(
            "bad_day",
            "a span is day_from and day_to, YYYY-MM-DD, oldest first, at most 14 days, without day",
        )
    };
    match (day, from, to) {
        (day, None, None) => Ok((day, None)),
        (None, Some(from), Some(to)) => {
            let (first, last) = (
                Day::parse(&from).ok_or_else(bad)?,
                Day::parse(&to).ok_or_else(bad)?,
            );
            if first > last || last.before(SPAN_DAYS - 1).is_some_and(|edge| first < edge) {
                return Err(bad());
            }
            Ok((Some(from), Some(last)))
        }
        _ => Err(bad()),
    }
}
/// A search's `also` (#9773): its non-empty words, trimmed, every one
/// the model gave (#10529: no count).
fn also_words(also: Vec<String>) -> Vec<String> {
    also.into_iter()
        .map(|word| word.trim().to_owned())
        .filter(|word| !word.is_empty())
        .collect()
}
/// A search with `also`'s journal line (#9773): counts only, never a
/// word: how many other phrasings, the distinct content words of the query
/// and them ([`crate::search::content_words`]), the entries given, and how long
/// the search took. None without `also`.
fn also_journal(
    query: &str,
    also: &[String],
    entries: usize,
    took: std::time::Duration,
) -> Option<String> {
    if also.is_empty() {
        return None;
    }
    let terms: std::collections::BTreeSet<String> = std::iter::once(query)
        .chain(also.iter().map(String::as_str))
        .flat_map(crate::search::content_words)
        .collect();
    Some(format!(
        "pai-memory: recall also: {} other phrasings, {} terms, {entries} entries, search in {} ms",
        also.len(),
        terms.len(),
        took.as_millis()
    ))
}
fn value(response: Response) -> Value {
    serde_json::to_value(response).expect("the response contains JSON values only")
}

/// `"said_by":"guest"` on an answer's entry of the room's that a guest said
/// (#8639, [`Days::guest_ids`]); nothing on any other, so an answer with no
/// guest's entry is as before.
fn said_by_guest(entry: &mut Value, guests: &std::collections::BTreeSet<u64>, id: u64) {
    if guests.contains(&id) {
        entry["said_by"] = json!(pai_msgs::known::GUEST_SPEAKER);
    }
}

/// An agent task's `state` or `engine` as the memory takes it (#10672):
/// 1 to 32 of `a-z`, `-`, `_`.
fn state_word(word: &str) -> bool {
    (1..=32).contains(&word.len())
        && word
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b == b'-' || b == b'_')
}

/// #10738: an agent's task news line, in a recall's or search's answer,
/// with the tasks it tells (`agent_tasks`, [`Days::agent_tasks`]): what was
/// asked, how it ended, and the Harness agent it can be asked again by.
/// Counted in the request's `max_bytes` (`room`, what the records left), as
/// `changed_by` and `next` are: tasks that do not fit are left out.
fn with_agent_tasks(
    entry: &mut Value,
    tasks: &std::collections::HashMap<u64, Vec<Value>>,
    id: u64,
    room: &mut usize,
) {
    if let Some(tasks) = tasks.get(&id) {
        let tasks = json!(tasks);
        let bytes = tasks.to_string().len();
        if bytes <= *room {
            *room -= bytes;
            entry["agent_tasks"] = tasks;
        }
    }
}

/// A recall's answer, each kept entry with the day it is about (`on`) as
/// `kept` and `search` give it (#3987): the voice tells it apart from the
/// day it was said. Older readers ignore it.
/// With `strength`, each entry whose own words are a plan or a maybe says so
/// ([`label_entry`]).
fn recalled_with_days(
    store: &Days,
    person: &Person,
    entries: &[Entry],
    strength: bool,
    max_bytes: usize,
) -> Result<Value> {
    let mut answer = value(Response::Recalled {
        entries: entries.to_vec(),
    });
    let days = store.event_days(person)?;
    let said = store.last_said(person)?;
    let guests = store.guest_ids(person)?;
    let tasks = store.agent_tasks(person)?;
    let mut room = max_bytes.saturating_sub(entries.iter().map(Entry::bytes).sum());
    if let Some(told) = answer["entries"].as_array_mut() {
        for (told, entry) in told.iter_mut().zip(entries) {
            said_by_guest(told, &guests, entry.id());
            with_agent_tasks(told, &tasks, entry.id(), &mut room);
            if let (Entry::Kept(_), Some(day)) = (entry, days.get(&entry.id())) {
                told["on"] = json!(day);
            }
            if let (Entry::Kept(_), Some(at)) = (entry, said.get(&entry.id())) {
                told["last_said_unix_ms"] = json!(at);
            }
            if strength {
                let words = match entry {
                    Entry::Exchange(exchange) => &exchange.heard,
                    Entry::Kept(kept) => &kept.text,
                };
                label_entry(told, words);
            }
        }
    }
    Ok(answer)
}

/// `strength` on a reply's entry when `words` are a plan or a maybe; none
/// for a line as said (the memory owner's Tiers-ideas plan, 3 Nov, P2). An
/// exchange is read by what was heard, never by what the lamp said.
fn label_entry(entry: &mut Value, words: &str) {
    if let Some(label) = Strength::of(words).label() {
        entry["strength"] = json!(label);
    }
}

/// A session's note with each fact's `strength`, within the same `cap`: a
/// labelled note that would pass it leaves out its last facts, the least
/// first by the note's own order, and their ids with them, so the note
/// never says more than it did and no fact is told without its label. A
/// note that isn't the store's JSON (an empty one, under a small cap) is as
/// it was. The words are the note's own, so a frozen note is labelled the
/// same at every open.
fn labelled_note(mut note: Value, cap: usize) -> Value {
    let Some(mut quoted) = note["note"]
        .as_str()
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
    else {
        return note;
    };
    let Some(facts) = quoted["facts"].as_array_mut() else {
        return note;
    };
    for fact in facts.iter_mut() {
        let words = fact["text"].as_str().unwrap_or_default().to_owned();
        label_entry(fact, &words);
    }
    let mut text = quoted.to_string();
    while text.len() > cap {
        let Some(gone) = quoted["facts"].as_array_mut().and_then(Vec::pop) else {
            break;
        };
        if let Some(ids) = note["source_ids"].as_array_mut() {
            ids.retain(|id| *id != gone["id"]);
        }
        text = quoted.to_string();
    }
    note["note"] = json!(text);
    note
}

fn legacy(store: &mut Days, request: Request) -> Result<Value> {
    Ok(match request {
        Request::Append {
            person,
            at_unix_ms,
            heard,
            said,
            speaker,
        } => value(Response::Added {
            id: store.append_ruled_by(
                &one(person)?,
                at_unix_ms,
                &heard,
                &said,
                &[],
                &[],
                speaker.as_deref(),
            )?,
        }),
        // #2510: a correction, checked here, of a kept thing the session
        // was shown; refused, nothing is written. With `once`, a
        // "correction" in the very words of the kept thing it names
        // ([`Days::restates`]) is that kept thing said again, as `once`
        // answers it below: no new version (C81 on lamp-06c1, 5 Nov: "gym
        // locker code 441" said twice came back as `replaces` of itself and
        // was kept as a new id, never marked said again). A guest's kept
        // thing said so by the household is the household's own, new and
        // unmarked, as `once` keeps it (Reviewer-four's P2 on #8903).
        Request::Remember {
            person,
            at_unix_ms,
            text,
            source_ids,
            replaces: Some(old),
            shown,
            on,
            speaker,
            once,
            ..
        } if once && store.restates(&one(person.clone())?, at_unix_ms, &text, old, &shown)? => {
            match store.remember_on_by(
                &one(person)?,
                at_unix_ms,
                &text,
                &source_ids,
                true,
                on.as_deref(),
                speaker.as_deref(),
            )? {
                (id, true) => json!({"ok":true,"id":id,"existing":true}),
                (id, false) => value(Response::Added { id }),
            }
        }
        Request::Remember {
            person,
            at_unix_ms,
            text,
            source_ids,
            replaces: Some(old),
            shown,
            on,
            speaker,
            ..
        } => {
            let id = store.remember_replacing_on_by(
                &one(person)?,
                at_unix_ms,
                &text,
                &source_ids,
                old,
                &shown,
                on.as_deref(),
                speaker.as_deref(),
            )?;
            json!({"ok":true,"id":id,"replaced":old})
        }
        Request::Remember {
            person,
            at_unix_ms,
            text,
            source_ids,
            once: false,
            on,
            speaker,
            ..
        } => value(Response::Added {
            id: store
                .remember_on_by(
                    &one(person)?,
                    at_unix_ms,
                    &text,
                    &source_ids,
                    false,
                    on.as_deref(),
                    speaker.as_deref(),
                )?
                .0,
        }),
        // #2176: what this person already keeps (the same words, ignoring
        // case, spacing and a final punctuation mark) is that kept thing; no
        // entry is written, and it gains these `source_ids`.
        Request::Remember {
            person,
            at_unix_ms,
            text,
            source_ids,
            once: true,
            on,
            speaker,
            ..
        } => match store.remember_on_by(
            &one(person)?,
            at_unix_ms,
            &text,
            &source_ids,
            true,
            on.as_deref(),
            speaker.as_deref(),
        )? {
            (id, true) => json!({"ok":true,"id":id,"existing":true}),
            (id, false) => value(Response::Added { id }),
        },
        Request::Kept {
            person,
            max_bytes,
            observations,
            app_facts,
            before_id,
        } => {
            let person = one(person)?;
            // A forget about a thing's own listing (#7415): the person's app
            // facts alone, by the same ids, a page below `before_id`.
            if app_facts {
                if observations {
                    return Err(Error::new(
                        "bad_request",
                        "app_facts lists app facts alone, without observations",
                    ));
                }
                let (facts, more) = store.kept_app_facts(
                    &person,
                    max_bytes.unwrap_or(4096).min(16384) as usize,
                    before_id,
                )?;
                let (entries, sources): (Vec<_>, Vec<_>) = facts.into_iter().unzip();
                let mut answer = value(Response::Kept { entries });
                // More below this page's oldest id, past `max_bytes`.
                answer["more"] = json!(more);
                // Each fact's source (`app:<name>`), so a forget about an
                // app's words takes that app's facts together (#8228).
                if let Some(entries) = answer["entries"].as_array_mut() {
                    for (entry, source) in entries.iter_mut().zip(sources) {
                        entry["source"] = json!(source);
                    }
                }
                return Ok(answer);
            }
            if before_id.is_some() {
                return Err(Error::new("bad_request", "before_id pages app_facts only"));
            }
            let kept = store.kept_with(
                &person,
                max_bytes.unwrap_or(4096).min(16384) as usize,
                observations,
            )?;
            let mut answer = value(Response::Kept {
                entries: kept.clone(),
            });
            // As search: the day a kept thing is about, so the voice tells it
            // apart from the day it was said (#3987). Older readers ignore it.
            // And when it was last said, when said again since it was kept
            // (#4753); older readers ignore it.
            let days = store.event_days(&person)?;
            let said = store.last_said(&person)?;
            let guests = store.guest_ids(&person)?;
            if let Some(entries) = answer["entries"].as_array_mut() {
                for (entry, kept) in entries.iter_mut().zip(&kept) {
                    said_by_guest(entry, &guests, kept.id);
                    if let Some(day) = days.get(&kept.id) {
                        entry["on"] = json!(day);
                    }
                    if let Some(at) = said.get(&kept.id) {
                        entry["last_said_unix_ms"] = json!(at);
                    }
                }
            }
            answer
        }
        Request::Recall {
            person,
            query,
            day,
            limit,
            max_bytes,
        } => {
            let person = one(person)?;
            let asked = ask(query.as_deref(), day.as_deref(), limit, max_bytes)?;
            let entries = store.recall(&person, &asked)?;
            recalled_with_days(store, &person, &entries, false, asked.max_bytes)?
        }
        Request::ForgetLast { person, kind } => value(Response::Forgot {
            removed: store.forget_last(&one(person)?, kind)?,
        }),
        Request::ForgetAll { person } => value(Response::Emptied {
            removed: store.forget_all(some(person, false)?.as_ref())?,
        }),
        // The app's removal of a person: theirs and their rules scope in
        // one transaction (`Days::forget_person`). Counts only.
        Request::ForgetPerson { person } => {
            let person = match person {
                Who::Id(id) if pai_msgs::known::is_person_id(&id) => one(Who::Id(id))?,
                _ => {
                    return Err(Error::new(
                        "bad_person",
                        "forget_person takes the id of one person the eyes know",
                    ));
                }
            };
            let (removed, rules) = store.forget_person(&person)?;
            json!({"ok":true,"removed":removed,"rules":rules})
        }
        Request::Status { person } => value(Response::Status {
            people: store.status(some(person, true)?.as_ref())?,
        }),
    })
}
fn extra(store: &mut Days, request: Extra, now: u64) -> Result<Value> {
    Ok(match request {
        Extra::AppendLinked {
            person,
            at_unix_ms,
            heard,
            said,
            source_ids,
            rule_ids,
            speaker,
            keeper,
            keeper_ids,
            category,
            asks,
        } => {
            if category
                .as_deref()
                .is_some_and(|category| category != pai_msgs::known::AGENT_TASK)
                || category.is_some() == asks.is_empty()
                || asks.len() > 8
                || asks.iter().any(|ask| {
                    !state_word(&ask.state)
                        || !(ask.engine.is_empty() || state_word(&ask.engine))
                        || ![&ask.machine, &ask.agent_id, &ask.engine_session]
                            .iter()
                            .all(|handle| {
                                handle.len() <= 128 && handle.bytes().all(|b| b.is_ascii_graphic())
                            })
                })
            {
                return Err(Error::new(
                    "bad_request",
                    "an exchange's category is agent_task with 1 to 8 asks, each with its state, or none without any",
                ));
            }
            let agent_task = category.map(|_| asks.as_slice());
            if keeper.is_none() && !keeper_ids.is_empty() {
                return Err(Error::new(
                    "bad_request",
                    "keeper_ids are a keeper's, and no keeper was given",
                ));
            }
            let keeper = keeper.as_deref().map(|keeper| (keeper, &keeper_ids[..]));
            json!({"ok":true,"id":store.append_keeper(&one(person)?,at_unix_ms,(&heard,&said),&source_ids,&rule_ids,speaker.as_deref(),keeper,agent_task)?})
        }
        Extra::ForgetSaid { person, speaker } => {
            if one(person)?.as_str() != Person::EVERYONE {
                return Err(Error::new(
                    "bad_person",
                    "forget_said is the room's: who said a line is kept only for the room's",
                ));
            }
            json!({"ok":true,"removed":store.forget_said(&speaker)?})
        }
        Extra::Search {
            person,
            query,
            day,
            limit,
            max_bytes,
            history,
            day_from,
            day_to,
            recall_v2,
            newer_first,
            strength,
            nightly,
            stem,
            not_ids,
            guest,
            day_lines,
            spread,
            fused,
            meaning_within_ms,
            meaning_query,
            alias,
            meant,
            also,
            follow_ms,
            changes,
        } => {
            // `more` is said only for a span of days (#3627); dated kept
            // entries can still carry `on` without a span (#3987).
            let spanned = day_from.is_some();
            let (day, last_day) = span(day, day_from, day_to)?;
            let person = one(person)?;
            // A known person's own lines only: in the room's, one speaker's
            // line could mark another's `earlier` (the HOLD on #5049).
            let newer_first = newer_first && person.as_str() != Person::EVERYONE;
            let days = nightly_days(&day, last_day);
            // `alias`: the names the query's role words stand for, read once
            // for the query, for the search and its answer (each `also` word
            // reads them again for itself); never without `alias`.
            let aliases = if alias {
                Some(store.alias_names(&person, &query)?)
            } else {
                None
            };
            let wider = Wider {
                last_day,
                second: recall_v2,
                newer_first,
                stem,
                not_ids: &not_ids,
                guest,
                day_lines,
                spread,
                fused,
                meaning_within: meaning_within_ms.map(std::time::Duration::from_millis),
                meaning_query: meaning_query.as_deref(),
                alias,
                aliases: aliases.as_deref(),
            };
            let also = also_words(also);
            let started = std::time::Instant::now();
            let asked = ask(Some(&query), day.as_deref(), limit, max_bytes)?;
            let (records, more, meant_only) =
                store.search_wider_more(&person, &asked, &also, history, wider)?;
            // `changes` and `follow_ms`: the lines they add count in the
            // same `max_bytes` as the records; one that does not fit is
            // left out, so the answer stays as bounded as without them.
            let mut link_room = asked
                .max_bytes
                .saturating_sub(records.iter().map(|record| record.bytes()).sum());
            let own = person.as_str() != Person::EVERYONE;
            if let Some(line) = also_journal(&query, &also, records.len(), started.elapsed()) {
                eprintln!("{line}");
            }
            let mut entries = serde_json::to_value(&records).expect("records are JSON values only");
            // A kept thing said again since it was kept says when it was
            // last said (#4753); `at_unix_ms` stays when it was kept.
            let said = store.last_said(&person)?;
            let guests = store.guest_ids(&person)?;
            let tasks = store.agent_tasks(&person)?;
            if let Some(entries) = entries.as_array_mut() {
                for (entry, record) in entries.iter_mut().zip(&records) {
                    said_by_guest(entry, &guests, record.id);
                    if meant && meant_only.contains(&record.id) {
                        entry["meant"] = json!(true);
                    }
                    // `changes`: a known person's own line's newest change.
                    if changes
                        && own
                        && record.kind == "exchange"
                        && let Some(newer) = store.changed_by(
                            &person,
                            record.id,
                            record.at_unix_ms,
                            &record.heard,
                        )?
                        && newer.bytes() <= link_room
                    {
                        link_room -= newer.bytes();
                        entry["changed_by"] =
                            serde_json::to_value(&newer).expect("records are JSON values only");
                    }
                    // `follow_ms`: a known person's next line, said just
                    // after it.
                    if let Some(within) = follow_ms
                        && own
                        && record.kind == "exchange"
                        && let Some(next) =
                            store.next_said(&person, record.id, record.at_unix_ms, within)?
                        && next.bytes() <= link_room
                    {
                        link_room -= next.bytes();
                        entry["next"] =
                            serde_json::to_value(&next).expect("records are JSON values only");
                    }
                    // #10738: its tasks, from what the records and the
                    // lines above left.
                    with_agent_tasks(entry, &tasks, record.id, &mut link_room);
                    if let Some(day) = store.event_day(&person, record.id)? {
                        entry["on"] = json!(day);
                    }
                    if record.kind == "kept"
                        && let Some(at) = said.get(&record.id)
                    {
                        entry["last_said_unix_ms"] = json!(at);
                    }
                    if strength {
                        let words = if record.kind == "exchange" {
                            &record.heard
                        } else {
                            &record.text
                        };
                        label_entry(entry, words);
                    }
                    // Nightly pass B: an item listed among the observations
                    // says its kind and day. None exists with it off.
                    if record.kind == "observation"
                        && let Some((kind, day)) = store.nightly_kind(&person, record.id)?
                    {
                        entry["nightly"] = json!({"kind":kind,"day":day});
                    }
                }
            }
            // #2510: with history, a replaced version says until when it
            // held, the newer version's `at_unix_ms`. Without, as before.
            if history && let Some(entries) = entries.as_array_mut() {
                for (entry, record) in entries.iter_mut().zip(&records) {
                    if !record.active
                        && let Some(until) = store.replaced_at(&person, record.id)?
                    {
                        entry["until_unix_ms"] = json!(until);
                    }
                }
            }
            // `newer_first`: one a later one of these corrects says so.
            if newer_first && let Some(entries) = entries.as_array_mut() {
                for (entry, earlier) in entries.iter_mut().zip(Days::earlier(&records)) {
                    if earlier {
                        entry["earlier"] = json!(true);
                    }
                }
            }
            // #3627: for a span, whether more matched than was given, by
            // count or bytes.
            let mut found = json!({"ok":true,"entries":entries});
            if spanned {
                found["more"] = json!(more);
            }
            // `alias`: the names the query's role words stood for, so the
            // voice can tell a line found by one (its
            // the role-name alias). Absent without `alias`.
            if let Some(aliases) = aliases {
                found["aliases"] = json!(aliases);
            }
            if nightly {
                found["nightly"] = json!(store.nightly_find(
                    &person,
                    Some(&query),
                    recall_v2,
                    days,
                    NIGHTLY_MOST,
                    NIGHTLY_BYTES
                )?);
            }
            found
        }
        Extra::Recall {
            person,
            query,
            day,
            limit,
            max_bytes,
            day_from,
            day_to,
            recall_v2,
            newer_first,
            strength,
            nightly,
            stem,
            not_ids,
            guest,
            day_lines,
            spread,
            alias,
        } => {
            // `more` is said only for a span of days (#3627); dated kept
            // entries can still carry `on` without a span (#3987).
            let spanned = day_from.is_some();
            let (day, last_day) = span(day, day_from, day_to)?;
            let person = one(person)?;
            // A known person's own lines only: in the room's, one speaker's
            // line could mark another's `earlier` (the HOLD on #5049).
            let newer_first = newer_first && person.as_str() != Person::EVERYONE;
            let days = nightly_days(&day, last_day);
            let wider = Wider {
                last_day,
                second: recall_v2,
                newer_first,
                stem,
                not_ids: &not_ids,
                guest,
                day_lines,
                spread,
                fused: false,
                meaning_within: None,
                meaning_query: None,
                alias,
                aliases: None,
            };
            let asked = ask(query.as_deref(), day.as_deref(), limit, max_bytes)?;
            let (entries, more) = store.recall_wider_more(&person, &asked, wider)?;
            let mut recalled =
                recalled_with_days(store, &person, &entries, strength, asked.max_bytes)?;
            // `newer_first`: as search. A recall's entries stay in time
            // order, so only the flag says it.
            if newer_first && let Some(told) = recalled["entries"].as_array_mut() {
                for (told, earlier) in told.iter_mut().zip(Days::earlier_entries(&entries)) {
                    if earlier {
                        told["earlier"] = json!(true);
                    }
                }
            }
            if spanned {
                recalled["more"] = json!(more);
            }
            if nightly {
                recalled["nightly"] = json!(store.nightly_find(
                    &person,
                    query.as_deref(),
                    recall_v2,
                    days,
                    NIGHTLY_MOST,
                    NIGHTLY_BYTES
                )?);
            }
            recalled
        }
        Extra::Forget {
            person,
            id,
            selective,
        } => {
            json!({"ok":true,"removed":store.forget_linked(&one(person)?,id,selective)?})
        }
        Extra::SessionOpen {
            person,
            session,
            max_bytes,
            profile,
            strength,
            role,
            rich,
            habits,
            nightly_summary,
        } => {
            let person = one(person)?;
            let asked = match max_bytes {
                Some(asked) => usize::try_from(asked).unwrap_or(usize::MAX),
                None if rich => crate::days::RICH_NOTE_BYTES,
                None => crate::days::NOTE_BYTES,
            };
            let cap = crate::days::note_cap(&person, asked, rich);
            let snapshot = store.session_open_about(
                &person,
                &session,
                cap,
                profile,
                rich,
                nightly_summary,
                habits,
            )?;
            let mut answer = if strength {
                let snapshot = serde_json::to_value(&snapshot).expect("a note is JSON values only");
                json!({"ok":true,"snapshot":labelled_note(snapshot, cap)})
            } else {
                json!({"ok":true,"snapshot":snapshot})
            };
            // The room's note names its facts a guest said (#8639), so the
            // voice tells each as a guest's; a note with none is as before.
            let guests = store.guest_ids(&person)?;
            let ids: Vec<u64> = answer["snapshot"]["source_ids"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_u64)
                .filter(|id| guests.contains(id))
                .collect();
            if !ids.is_empty() {
                answer["snapshot"]["guest_ids"] = json!(ids);
            }
            if role {
                answer["role"] = json!(store.role(&person)?);
            }
            answer
        }
        Extra::RoleSet { person, name } => {
            let _ = (person, name);
            return Err(Error::new(
                "stale_session",
                "role writes require an admitted session",
            ));
        }
        Extra::RoleEnd { person } => {
            let _ = person;
            return Err(Error::new(
                "stale_session",
                "role writes require an admitted session",
            ));
        }
        Extra::RoleSetSession {
            person,
            session,
            generation,
            name,
        } => {
            store.role_set_session(&one(person)?, &session, generation, &name)?;
            json!({"ok":true})
        }
        Extra::RoleEndSession {
            person,
            session,
            generation,
        } => {
            json!({"ok":true,"ended":store.role_end_session(&one(person)?, &session, generation)?})
        }
        Extra::SessionClose { person, session } => {
            store.session_close(&one(person)?, &session)?;
            json!({"ok":true})
        }
        Extra::FollowUp {
            person,
            events,
            until_asked,
        } => {
            json!({"ok":true,"follow_up":store.follow_up_until_asked(&one(person)?,events,until_asked)?})
        }
        Extra::FollowUpAsked { person, id } => {
            json!({"ok":true,"asked":store.follow_up_asked(&one(person)?,id)?})
        }
        Extra::FollowUpUnoffered { person, id } => {
            json!({"ok":true,"unoffered":store.follow_up_unoffered(&one(person)?,id)?})
        }
        Extra::ConversationEnd {
            person,
            conversation,
            source_ids,
            previous_ids,
            submit,
        } => {
            let person = one(person)?;
            // Ids it no longer has (a forget since) are passed over and
            // counted, never the end refused for them (#2176 row 13), not
            // even when none is left (N12).
            let (source_ids, unknown) = store.known_sources(&person, &source_ids)?;
            if unknown > 0 && source_ids.is_empty() {
                eprintln!(
                    "pai-memory: conversation_end named {unknown} source(s) it no longer has; closed with nothing to observe"
                );
            } else if unknown > 0 {
                eprintln!(
                    "pai-memory: conversation_end named {unknown} source(s) it no longer has; ended with the rest"
                );
            }
            if unknown > 0 && source_ids.is_empty() {
                // Every exchange it named was forgotten since (a forget or
                // forget_everything in the open conversation, Friday's N12
                // on #3504): it closes, with nothing to observe and no job,
                // never refused. Nothing of it is stored.
                if submit {
                    json!({"ok":true,"submitted":false,"reason":"forgotten"})
                } else {
                    json!({"ok":true,"reason":"forgotten"})
                }
            } else if submit {
                store.validate_conversation_submission(
                    &person,
                    &conversation,
                    &source_ids,
                    &previous_ids,
                )?;
                // There is no adapter to take this work. Do not fill the
                // preparation queue or build model input that nobody uses.
                json!({"ok":true,"submitted":false,"reason":"model_unconfigured"})
            } else {
                json!({"ok":true,"input":store.conversation_end_with(&person,&conversation,&source_ids,&previous_ids)?})
            }
        }
        Extra::TidyApply {
            person,
            job,
            observations,
        } => {
            json!({"ok":true,"ids":store.tidy_apply(&one(person)?,&job,&tidy::Output{observations})?})
        }
        Extra::TalkNote {
            person,
            text,
            source_ids,
        } => {
            json!({"ok":true,"id":store.talk_note(&one(person)?,&text,&source_ids)?})
        }
        Extra::TalkNotes {
            person,
            query,
            day_from,
            day_to,
            limit,
            max_bytes,
        } => {
            let days = match (day_from, day_to) {
                (None, None) => None,
                (Some(from), Some(to)) => {
                    let bad = || {
                        Error::new(
                            "bad_day",
                            "day_from and day_to are YYYY-MM-DD, oldest first",
                        )
                    };
                    let (from, to) = (
                        Day::parse(&from).ok_or_else(bad)?,
                        Day::parse(&to).ok_or_else(bad)?,
                    );
                    if from > to {
                        return Err(bad());
                    }
                    Some((from, to))
                }
                _ => {
                    return Err(Error::new("bad_day", "day_from and day_to come together"));
                }
            };
            let (notes, more) = store.talk_notes(
                &one(person)?,
                query.as_deref(),
                days,
                limit.unwrap_or(crate::days::TALK_NOTES_MOST),
                max_bytes.unwrap_or(crate::days::TALK_NOTES_BYTES),
            )?;
            let notes: Vec<Value> = notes
                .into_iter()
                .map(|(id, day, text)| json!({"id":id,"day":day,"text":text}))
                .collect();
            json!({"ok":true,"talk_notes":notes,"more":more})
        }
        Extra::NightlyPrepare {
            person,
            day,
            after_id,
            settle,
            knowledge,
        } => match store.nightly_prepare(&one(person)?, &day, after_id, settle, knowledge)? {
            Some(input) => json!({"ok":true,"input":input}),
            None => json!({"ok":true,"reason":"nothing"}),
        },
        Extra::NightlyApply {
            person,
            job,
            proposal,
            patterns,
            feelings,
            settle,
        } => store.nightly_apply(&one(person)?, &job, &proposal, patterns, feelings, settle)?,
        Extra::NightlyPending { days_back } => {
            let pending: Vec<Value> = store
                .nightly_pending(days_back)?
                .into_iter()
                .map(|(person, day)| json!({"person":person,"day":day}))
                .collect();
            json!({"ok":true,"pending":pending})
        }
        Extra::WeeklyPrepare { person, week } => {
            match store.weekly_prepare(&one(person)?, &week)? {
                Some(input) => json!({"ok":true,"input":input}),
                None => json!({"ok":true,"reason":"nothing"}),
            }
        }
        Extra::WeeklyApply {
            person,
            job,
            proposal,
        } => store.weekly_apply(&one(person)?, &job, &proposal)?,
        Extra::Chapters {
            person,
            day_from,
            day_to,
        } => {
            let bad = || {
                Error::new(
                    "bad_day",
                    "day_from and day_to are YYYY-MM-DD, oldest first, together",
                )
            };
            let days = match (day_from, day_to) {
                (None, None) => None,
                (Some(from), Some(to)) => {
                    let (first, last) = (
                        Day::parse(&from).ok_or_else(bad)?,
                        Day::parse(&to).ok_or_else(bad)?,
                    );
                    if first > last {
                        return Err(bad());
                    }
                    Some((first.to_string(), last.to_string()))
                }
                _ => return Err(bad()),
            };
            json!({"ok":true,"chapters":store.chapters(&one(person)?, days)?})
        }
        Extra::SummaryPrepare {
            person,
            owner,
            feelings,
        } => match store.summary_prepare(&one(person)?, owner, feelings)? {
            Some(input) => json!({"ok":true,"input":input}),
            None => json!({"ok":true,"reason":"nothing"}),
        },
        Extra::SummaryApply {
            person,
            job,
            proposal,
        } => store.summary_apply(&one(person)?, &job, &proposal)?,
        Extra::Summary { person } => json!({"ok":true,"summary":store.summary(&one(person)?)?}),
        Extra::AboutMe { person, run } => store.about_me(&one(person)?, run.unwrap_or(0))?,
        Extra::ForgetMark { person } => {
            store.forget_mark(&one(person)?)?;
            json!({"ok":true})
        }
        Extra::ServiceRecord {
            person,
            key,
            service,
            action,
            status,
            reason,
            detail,
            result_id,
            asked_unix_ms,
            changed_unix_ms,
            links,
            replaced_by,
            source_kind,
            source_ref,
            summary,
            deed_unix_ms,
        } => {
            let kept = store.service_record_put(
                &one(person)?,
                &crate::service_records::RecordIn {
                    key,
                    service,
                    action,
                    status,
                    reason,
                    detail,
                    result_id,
                    asked_unix_ms,
                    changed_unix_ms,
                    links,
                    replaced_by,
                    source_kind,
                    source_ref,
                    summary,
                    deed_unix_ms,
                },
            )?;
            json!({"ok":true,"status":kept})
        }
        Extra::LinkedRecord {
            source_kind,
            task,
            run,
            n,
            action,
            status,
            deed_unix_ms,
            summary,
            source_ref,
        } => {
            let (key, kept) = store.linked_record_put(
                &crate::service_records::LinkedIn {
                    source_kind,
                    task,
                    run,
                    n,
                    action,
                    status,
                    deed_unix_ms,
                    summary,
                    source_ref,
                },
                now,
            )?;
            json!({"ok":true,"status":kept,"key":key})
        }
        Extra::ServiceRecords {
            person,
            limit,
            about,
            linked_most,
            key,
        } => {
            let limit = limit.unwrap_or(crate::service_records::LIST_MOST as u64) as usize;
            let linked_most = linked_most.map(|most| usize::try_from(most).unwrap_or(usize::MAX));
            let records = match (key, about) {
                (Some(key), _) => store.service_record_keyed(&one(person)?, &key)?,
                (None, about) => match about {
                    Some(about) => {
                        store.service_records_about(&one(person)?, &about, limit, linked_most)?
                    }
                    None => store.service_records(&one(person)?, limit)?,
                },
            };
            json!({"ok":true,"records":records})
        }
        Extra::ServiceContact {
            person,
            name,
            address,
            at_unix_ms,
        } => {
            let kept = store.service_contact_put(&one(person)?, &name, &address, at_unix_ms)?;
            json!({"ok":true,"kept":kept})
        }
        Extra::ServiceContacts { person, name } => {
            json!({"ok":true,"contacts":store.service_contacts(&one(person)?, name.as_deref())?})
        }
        Extra::ServiceContactsForget { person, about, all } => {
            let person = one(person)?;
            if all {
                json!({"ok":true,"removed":store.service_contacts_forget_all(&person)?})
            } else {
                let forgot = store.service_contacts_forget(&person, &about)?;
                json!({"ok":true,"removed":forgot.removed,"records":forgot.records,"addresses":forgot.addresses})
            }
        }
        Extra::ForgotExchanges { token } => {
            let (page, more) = token
                .and_then(|token| store.forgot_page(&token, MOST_PAGED_EXCHANGES))
                .ok_or_else(|| {
                    Error::new(
                        "rest_gone",
                        "no rest is kept under this token (another store's, let go or paged out)",
                    )
                })?;
            json!({"ok":true,"exchanges":exchanges_value(&page),"more":more})
        }
        Extra::HistoryEpoch {} => json!({"ok":true,"epoch":store.history_epoch()}),
        Extra::HistoryUnsent { after } => store.history_unsent(after)?,
        Extra::HistoryUnsentDone { from, to } => {
            json!({"ok":true,"removed":store.history_unsent_done(from, to)?})
        }
        Extra::RememberAppFact {
            person,
            source,
            name,
            at_unix_ms,
            text,
        } => {
            let person = Person::new(&person).ok_or_else(|| {
                Error::new(
                    "not_known",
                    "an app's fact is kept only for the lamp's known person",
                )
            })?;
            value(Response::Added {
                id: store.remember_app_fact(&person, &source, &name, at_unix_ms, &text)?,
            })
        }
        Extra::ForgetAppFacts { source } => {
            json!({"ok":true,"removed":store.forget_app_facts(&source)?})
        }
        Extra::ExchangesForget { person, about } => {
            json!({"ok":true,"removed":store.exchanges_forget(&one(person)?, &about)?})
        }
        Extra::ServiceRecordsForget { person, about, all } => {
            let person = one(person)?;
            let removed = if all {
                store.service_records_forget_all(&person)?
            } else {
                store.service_records_forget(&person, &about)?
            };
            json!({"ok":true,"removed":removed})
        }
        Extra::Adopt { person, to, ids } => {
            let to = one(Who::Id(to))?;
            let moved = store.adopt(&one(person)?, &to, &ids)?;
            json!({"ok":true,"moved":moved.len(),"ids":moved})
        }
        Extra::HistoryIssued {} => {
            let issued: serde_json::Map<String, Value> = store
                .issued()?
                .into_iter()
                .map(|(scope, last)| (scope, json!(last)))
                .collect();
            json!({"ok":true,"epoch":store.history_epoch(),"issued":issued})
        }
        Extra::ExchangesAfter {
            person,
            after,
            limit,
        } => {
            let (exchanges, more) =
                store.exchanges_after(&one(person)?, after, limit.unwrap_or(20))?;
            json!({"ok":true,"exchanges":exchanges,"more":more})
        }
        Extra::Semantic {
            person,
            query,
            limit,
        } => {
            let limit = usize::try_from(limit.unwrap_or(6)).unwrap_or(usize::MAX);
            let found: Vec<Value> = store
                .semantic_find(&one(person)?, &query, limit)?
                .into_iter()
                .map(|(id, score)| json!({"id":id,"score":(f64::from(score) * 1000.0).round() / 1000.0}))
                .collect();
            json!({"ok":true,"found":found})
        }
    })
}

/// The most exchange ids a forget's answer names (#7771), so it stays
/// inside the voice's 8 KiB at the longest turn id (about 65 bytes told,
/// [`pai_msgs::history_turn_id`] of a 32-character scope): the rest wait
/// in memory, paged by
/// `forgot_exchanges` ([`MOST_PAGED_EXCHANGES`] a page), and the answer
/// says `"exchanges_more":true`. Every removed id is told: none is ever
/// cut into a delete of more.
pub const MOST_TOLD_EXCHANGES: usize = 100;
/// The most ids a `forgot_exchanges` page names: under 64 KiB at the
/// longest turn id.
pub const MOST_PAGED_EXCHANGES: usize = 900;

/// Removed exchanges.
type Gone = Vec<crate::days::Forgot>;

/// `gone` by scope, each its turn id ([`pai_msgs::history_turn_id`]) in
/// id order, as an answer's `exchanges`.
pub(crate) fn exchanges_value(gone: &[crate::days::Forgot]) -> Value {
    let mut scopes: std::collections::BTreeMap<&str, Vec<(u64, &str)>> = Default::default();
    for forgot in gone {
        scopes
            .entry(&forgot.scope)
            .or_default()
            .push((forgot.id, &forgot.turn));
    }
    let mut told = serde_json::Map::new();
    for (scope, mut turns) in scopes {
        turns.sort_unstable();
        turns.dedup();
        let turns: Vec<&str> = turns.into_iter().map(|(_, turn)| turn).collect();
        told.insert(scope.to_owned(), json!(turns));
    }
    Value::Object(told)
}

/// What a forget removed of exchanges, for the voice to delete the same
/// turns on the account (#7771): `except`'s own left out (a known person's
/// forget everything, told whole by the voice), sorted, the first
/// [`MOST_TOLD_EXCHANGES`] to tell now and the rest to page. Ids only,
/// never words.
fn exchanges_told(mut gone: Gone, except: &str) -> (Gone, Gone) {
    gone.retain(|forgot| forgot.scope != except);
    gone.sort_unstable();
    gone.dedup();
    let rest = gone.split_off(gone.len().min(MOST_TOLD_EXCHANGES));
    (gone, rest)
}

pub fn answer(store: &mut Days, line: &[u8], now: u64) -> protocol::Answer {
    let mut op = "?".to_owned();
    let mut who = "?".to_owned();
    // Only this request's forgets are told in its answer.
    store.take_forgot();
    store.take_unsent();
    store.unsent_asked = false;
    let result = (|| -> Result<Value> {
        if line.len() > protocol::MOST_LINE_BYTES {
            return Err(Error::new("too_long", "a request line is at most 64 KiB"));
        }
        store.maintain(now)?;
        let mut parsed: Value = serde_json::from_slice(line)
            .map_err(|_| Error::new("bad_json", "the request is not JSON"))?;
        // A forget the voice asked to keep for the account's history
        // (`PAI_HISTORY_FORGET=on`): the field is taken off before the
        // request is read, so it is a forget as any other besides.
        let unsent_asked = parsed
            .get("op")
            .and_then(Value::as_str)
            .is_some_and(|op| pai_msgs::MEMORY_FORGETS_TELLING_EXCHANGES.contains(&op))
            && parsed
                .as_object_mut()
                .and_then(|fields| fields.remove(pai_msgs::MEMORY_HISTORY_UNSENT_FIELD))
                .is_some_and(|asked| asked == true);
        let parsed = parsed;
        let name = parsed
            .get("op")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::new("bad_request", "a request needs an op"))?;
        const NEW: &[&str] = &[
            "append_linked",
            "search",
            "forget",
            "session_open",
            "session_close",
            "follow_up",
            "follow_up_asked",
            "follow_up_unoffered",
            "conversation_end",
            "tidy_apply",
            "adopt",
            "forget_said",
            "talk_note",
            "talk_notes",
            "nightly_prepare",
            "nightly_apply",
            "nightly_pending",
            "weekly_prepare",
            "weekly_apply",
            "chapters",
            "summary_prepare",
            "summary_apply",
            "summary",
            "about_me",
            "forget_mark",
            "role_set",
            "role_end",
            "role_set_session",
            "role_end_session",
            "service_record",
            "service_records",
            "service_records_forget",
            "linked_record",
            "service_contact",
            "service_contacts",
            "service_contacts_forget",
            "exchanges_forget",
            pai_msgs::app_fact::REMEMBER_OP,
            pai_msgs::app_fact::FORGET_OP,
            pai_msgs::MEMORY_FORGOT_EXCHANGES_OP,
            pai_msgs::MEMORY_HISTORY_EPOCH_OP,
            pai_msgs::MEMORY_HISTORY_UNSENT_OP,
            pai_msgs::MEMORY_HISTORY_UNSENT_DONE_OP,
            crate::history_store::ISSUED_OP,
            "exchanges_after",
        ];
        const OLD: &[&str] = &[
            "append",
            "remember",
            "kept",
            "recall",
            "forget_last",
            "forget_all",
            "forget_person",
            "status",
        ];
        let semantic = name == "semantic" && store.semantic_on();
        if !NEW.contains(&name) && !OLD.contains(&name) && !semantic {
            return Err(Error::new("unknown_op", "the memory operation is unknown"));
        }
        op = name.into();
        who = match parsed.get("person") {
            None => Person::EVERYONE.into(),
            Some(Value::Null) => "*".into(),
            Some(Value::String(s)) if Person::new(s).is_some() => s.clone(),
            _ => "?".into(),
        };

        // #2176: a recall with a span or the second version is the new one;
        // so is one with `newer_first`, or with `strength` (the Tiers-ideas
        // plan, P2).
        let wider = name == "recall"
            && [
                "day_from",
                "day_to",
                "recall_v2",
                "newer_first",
                "strength",
                "nightly",
                "stem",
                "not_ids",
                "guest",
                "day_lines",
                "spread",
                "alias",
            ]
            .iter()
            .any(|field| parsed.get(field).is_some());
        store.unsent_asked = unsent_asked;
        if NEW.contains(&name) || wider || semantic {
            extra(
                store,
                serde_json::from_value(parsed)
                    .map_err(|_| Error::new("bad_request", "invalid fields for this operation"))?,
                now,
            )
        } else {
            legacy(
                store,
                serde_json::from_value(parsed)
                    .map_err(|_| Error::new("bad_request", "invalid fields for this operation"))?,
            )
        }
    })();
    store.unsent_asked = false;
    // Meaning search's backend lets go of what this request removed (#9388).
    store.semantic_forgotten();
    let gone = store.take_forgot();
    let unsent = store.take_unsent();
    let result = result.map(|mut response| {
        if pai_msgs::MEMORY_FORGETS_TELLING_EXCHANGES.contains(&op.as_str())
            && response["ok"] == true
            && who != "*"
        {
            // A known person's forget everything is told whole by the
            // voice; the room's is told by its ids, as any other forget.
            let except = if op == "forget_all" && pai_msgs::known::is_person_id(&who) {
                who.as_str()
            } else {
                ""
            };
            let (told, rest) = exchanges_told(gone, except);
            if !told.is_empty() {
                response["exchanges"] = exchanges_value(&told);
            }
            if let Some(token) = store.keep_forgot_rest(rest) {
                response["exchanges_more"] = json!(true);
                response["exchanges_token"] = json!(token);
            }
            if let Some((from, to)) = unsent {
                response["unsent"] = json!([from, to]);
            }
        }
        response
    });
    let done = result.is_ok();
    let (response, outcome, storage_fault, wrote) = match result {
        Ok(response) => {
            // A `talk_notes` answer's are its notes: counted as `entries`
            // said 0 for each lookup on lamp-06c1 (30 Oct), found or not.
            let count = response
                .get("entries")
                .or_else(|| response.get("talk_notes"))
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            let outcome = format!("ok entries={count}");
            // Reads, maintenance and successful no-op removals must not
            // clear an earlier failure to add a record.
            let wrote = matches!(
                op.as_str(),
                "append" | "remember" | "append_linked" | "remember_app_fact"
            ) && response["existing"] != true;
            (response, outcome, false, wrote)
        }
        Err(e) => (
            match e.reason {
                None => json!({"ok":false,"error":e.code,"message":e.message}),
                Some(reason) => {
                    json!({"ok":false,"error":e.code,"reason":reason,"message":e.message})
                }
            },
            match e.reason {
                None => format!("refused error={}", e.code),
                Some(reason) => format!("refused error={} reason={reason}", e.code),
            },
            e.code == "storage",
            false,
        ),
    };
    // A `forget_all` or `forget_person` that was done, for `memory/forgot`:
    // `*` is every person's. A `forget_person` that was done is of a `p-`
    // id; its rules scope went with it and is not told apart.
    let forgot = (done && matches!(op.as_str(), "forget_all" | "forget_person")).then(|| match who
        .as_str()
    {
        "*" => protocol::Forgot::Every,
        id => protocol::Forgot::One(id.into()),
    });
    protocol::Answer {
        line: response.to_string(),
        log: format!("{op} person={who} {outcome}"),
        storage_fault,
        wrote,
        forgot,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{days::DATABASE, protocol::Forgot, store::Options};
    use std::{fs, path::PathBuf};

    const NOW: u64 = 1_791_892_800_000;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> (Self, Days) {
            let dir = std::env::temp_dir()
                .join(format!("lamp-days-protocol-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            let scratch = Self(dir);
            let store = scratch.open();
            (scratch, store)
        }

        fn open(&self) -> Days {
            Days::open(
                Options {
                    dir: self.0.clone(),
                    keep_days: 30,
                    local: crate::store::LocalTime::Offset(0),
                },
                NOW,
            )
            .unwrap()
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const NOW_MS: u64 = NOW;

    /// A forget about a thing after a long talk (lamp-06c1, 21 Nov: ~101
    /// matching turns): every matching turn goes, none other, and each is
    /// told, in the answer and its pages and in the account's history
    /// queue, once.
    #[test]
    fn a_forget_about_a_thing_takes_every_matching_turn_of_a_long_talk() {
        let (_scratch, mut store) = Scratch::new("forget-long-talk");
        let minh = "p-0123456789abcdef";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let mut coffee = Vec::new();
        for n in 0..101 {
            let added = send(
                &mut store,
                json!({"op":"append_linked","person":minh,"at_unix_ms":NOW,"heard":format!("coffee {n}"),"said":"ok","source_ids":[]}),
            );
            coffee.push(added["id"].as_u64().unwrap());
            if n % 10 == 0 {
                send(
                    &mut store,
                    json!({"op":"append_linked","person":minh,"at_unix_ms":NOW,"heard":format!("tea {n}"),"said":"ok","source_ids":[]}),
                );
            }
        }
        let about = send(
            &mut store,
            json!({"op":"exchanges_forget","person":minh,"about":[["coffee"]],"history_unsent":true}),
        );
        assert_eq!(about["removed"], 101, "{about}");
        let ids = |answer: &Value| -> Vec<String> {
            answer["exchanges"][minh]
                .as_array()
                .into_iter()
                .flatten()
                .map(|id| id.as_str().unwrap().to_owned())
                .collect()
        };
        let mut told = ids(&about);
        let mut token = about["exchanges_token"].as_str().map(str::to_owned);
        while let Some(t) = token {
            let page = send(&mut store, json!({"op":"forgot_exchanges","token":t}));
            told.extend(ids(&page));
            token = (page["more"] == true).then_some(t);
        }
        let turns: Vec<String> = coffee
            .iter()
            .map(|id| pai_msgs::history_turn_id(store.history_epoch(), minh, *id))
            .collect();
        let mut sorted = told.clone();
        sorted.sort_unstable();
        let mut expected = turns.clone();
        expected.sort_unstable();
        assert_eq!(sorted, expected);
        let range = about["unsent"].as_array().unwrap();
        let (from, to) = (range[0].as_u64().unwrap(), range[1].as_u64().unwrap());
        assert_eq!(to - from + 1, 101, "{about}");
        let unsent = store.history_unsent(0).unwrap();
        let queued: Vec<String> = unsent["exchanges"][minh]
            .as_array()
            .unwrap()
            .iter()
            .map(|turn| turn.as_str().unwrap().to_owned())
            .collect();
        assert_eq!(queued, turns, "{unsent}");
        let left: u64 = store
            .db
            .query_row(
                "SELECT count(*) FROM entries WHERE person=?1 AND kind='exchange'",
                [minh],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(left, 11, "the tea turns stay");
    }

    /// A forget about a thing is one transaction: a failure part way, here
    /// at the 61st of 101 turns, removes none of them and tells nothing.
    #[test]
    fn a_forget_about_a_thing_that_fails_part_way_removes_none() {
        let (_scratch, mut store) = Scratch::new("forget-atomic");
        let minh = "p-0123456789abcdef";
        for n in 0..101 {
            let line = json!({"op":"append_linked","person":minh,"at_unix_ms":NOW,"heard":format!("coffee {n}"),"said":"ok","source_ids":[]});
            answer(&mut store, line.to_string().as_bytes(), NOW);
        }
        store.unsent_asked = true;
        store
            .db
            .execute_batch(
                "CREATE TEMP TRIGGER fail_part_way BEFORE DELETE ON entries WHEN old.heard='coffee 60' BEGIN SELECT RAISE(ABORT,'part way'); END;",
            )
            .unwrap();
        let person = Person::new(minh).unwrap();
        let failed = store.exchanges_forget(&person, &[vec!["coffee".to_owned()]]);
        assert!(failed.is_err(), "{failed:?}");
        let left: u64 = store
            .db
            .query_row(
                "SELECT count(*) FROM entries WHERE person=?1 AND kind='exchange'",
                [minh],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(left, 101, "none removed");
        let queued: u64 = store
            .db
            .query_row("SELECT count(*) FROM history_unsent", [], |r| r.get(0))
            .unwrap();
        assert_eq!(queued, 0, "nothing queued for the account");
        assert!(store.take_forgot().is_empty());
        assert_eq!(store.take_unsent(), None);
    }

    /// #7771: a forget's answer names the exchanges it removed, by scope
    /// and id, for the voice to delete the same turns on the account; a
    /// forget of everything of a person's leaves their own out (the voice
    /// sends that person's whole history's delete) and names the room's
    /// lines it took; ids only, never words.
    #[test]
    fn a_forget_names_the_exchanges_it_removed_by_scope_and_id() {
        let (_scratch, mut store) = Scratch::new("forgot-exchanges");
        let minh = "p-0123456789abcdef";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let line = |store: &mut Days, person: &str, heard: &str| -> u64 {
            let added = send(
                store,
                json!({"op":"append_linked","person":person,"at_unix_ms":NOW,"heard":heard,"said":"ok","source_ids":[]}),
            );
            added["id"].as_u64().unwrap()
        };
        let first = line(&mut store, minh, "the blue scarf");
        let second = line(&mut store, minh, "coffee at nine");
        let third = line(&mut store, minh, "coffee again");
        // A forget by id: that exchange, and nothing else.
        let forgot = send(&mut store, json!({"op":"forget","person":minh,"id":first}));
        let turn =
            |store: &Days, id: u64| pai_msgs::history_turn_id(store.history_epoch(), minh, id);
        assert_eq!(
            forgot["exchanges"],
            json!({ minh: [turn(&store, first)] }),
            "{forgot}"
        );
        assert!(!forgot.to_string().contains("scarf"), "{forgot}");
        // A forget about a thing: each exchange it took.
        let about = send(
            &mut store,
            json!({"op":"exchanges_forget","person":minh,"about":[["coffee"]]}),
        );
        assert_eq!(about["removed"], 2, "{about}");
        assert_eq!(
            about["exchanges"],
            json!({ minh: [turn(&store, second), turn(&store, third)] }),
            "{about}"
        );
        // Nothing removed: nothing named.
        let none = send(&mut store, json!({"op":"forget","person":minh,"id":first}));
        assert!(none.get("exchanges").is_none(), "{none}");
        // Forget everything of theirs: their own are not listed.
        line(&mut store, minh, "tea later");
        let all = send(&mut store, json!({"op":"forget_all","person":minh}));
        assert_eq!(all["ok"], true, "{all}");
        assert!(all.get("exchanges").is_none(), "{all}");
        // Another request's answer never carries an earlier forget's.
        let status = send(&mut store, json!({"op":"status","person":minh}));
        assert!(status.get("exchanges").is_none(), "{status}");
    }

    /// #7771 (Backend3's (a) on #7957): the store's epoch is minted once,
    /// kept across a reopen and a person's or the room's forget
    /// everything, and changed by a wipe of everyone's (and so is a reset's
    /// new store's).
    #[test]
    fn the_history_epoch_is_kept_until_the_store_is_wiped() {
        let (scratch, mut store) = Scratch::new("epoch-kept");
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let epoch = |store: &mut Days| -> String {
            let told = send(store, json!({"op":"history_epoch"}));
            assert_eq!(told["ok"], true, "{told}");
            told["epoch"].as_str().unwrap().to_owned()
        };
        let first = epoch(&mut store);
        assert!(pai_msgs::is_history_epoch(&first), "{first}");
        assert_eq!(store.history_epoch(), first);
        drop(store);
        let mut store = scratch.open();
        assert_eq!(epoch(&mut store), first, "kept across a reopen");
        send(
            &mut store,
            json!({"op":"append","at_unix_ms":NOW,"heard":"hi"}),
        );
        send(
            &mut store,
            json!({"op":"forget_all","person":"p-0123456789abcdef"}),
        );
        send(&mut store, json!({"op":"forget_all"}));
        assert_eq!(epoch(&mut store), first, "kept across a scope's forget");
        let wiped = send(&mut store, json!({"op":"forget_all","person":null}));
        assert_eq!(wiped["ok"], true, "{wiped}");
        let second = epoch(&mut store);
        assert!(pai_msgs::is_history_epoch(&second), "{second}");
        assert_ne!(second, first, "a wipe mints a new epoch");
        drop(store);
        let mut store = scratch.open();
        assert_eq!(epoch(&mut store), second, "the new one is kept");
        drop(store);
        // A reset: a new store, a new epoch.
        fs::remove_dir_all(&scratch.0).unwrap();
        let mut store = scratch.open();
        let third = epoch(&mut store);
        assert!(third != first && third != second, "{third}");
    }

    /// #7771: two forgets of an exchange with the same scope and id, one
    /// before a wipe and one after, never tell the same turn id: the
    /// account's history never takes the second for the first's.
    #[test]
    fn a_forget_after_a_wipe_never_tells_an_earlier_turn_id() {
        let (scratch, mut store) = Scratch::new("epoch-wipe");
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let forgot = |store: &mut Days| -> (u64, String) {
            let id = send(store, json!({"op":"append","at_unix_ms":NOW,"heard":"hi"}))["id"]
                .as_u64()
                .unwrap();
            let forgot = send(store, json!({"op":"forget","id":id}));
            let told = forgot["exchanges"]["everyone"][0]
                .as_str()
                .unwrap()
                .to_owned();
            assert_eq!(
                pai_msgs::history_turn_scope(&told),
                Some("everyone"),
                "{told}"
            );
            assert!(told.ends_with(&format!(":{id}")), "{told}");
            (id, told)
        };
        let (_, before) = forgot(&mut store);
        send(&mut store, json!({"op":"forget_all","person":null}));
        let (_, after) = forgot(&mut store);
        assert_ne!(before, after);
        // A reset gives the same id again; its turn id differs.
        drop(store);
        fs::remove_dir_all(&scratch.0).unwrap();
        let mut store = scratch.open();
        let (first, reset) = forgot(&mut store);
        assert_eq!(first, 1, "a new store's ids start again");
        assert!(reset != before && reset != after, "{reset}");
    }

    /// #7771: a store made before epochs mints one on its first open and
    /// keeps it after.
    #[test]
    fn a_store_from_before_epochs_mints_one_on_open() {
        let (scratch, store) = Scratch::new("epoch-old");
        drop(store);
        rusqlite::Connection::open(scratch.0.join(crate::days::DATABASE))
            .unwrap()
            .execute("DELETE FROM settings WHERE key='history_epoch'", [])
            .unwrap();
        let store = scratch.open();
        let minted = store.history_epoch().to_owned();
        assert!(pai_msgs::is_history_epoch(&minted), "{minted}");
        drop(store);
        assert_eq!(scratch.open().history_epoch(), minted);
    }

    /// #7771 (the first builder's P2 on #7935): two big forgets in a row
    /// each keep their rest under their own token, a forget with no rest
    /// between replaces neither, every id of each is told, and a page asked
    /// with no token, another forget's paged-out token, or a token given
    /// before a restart is refused, never answered with another forget's.
    #[test]
    fn each_forgets_rest_is_kept_under_its_own_token() {
        let (scratch, mut store) = Scratch::new("forgot-tokens");
        let minh = "p-0123456789abcdef";
        let lan = "p-fedcba9876543210";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        for (person, word) in [(minh, "coffee"), (lan, "tea")] {
            for n in 0..250 {
                send(
                    &mut store,
                    json!({"op":"append_linked","person":person,"at_unix_ms":NOW,"heard":format!("{word} {n}"),"said":"ok","source_ids":[]}),
                );
            }
        }
        let ids = |answer: &Value, scope: &str| -> Vec<String> {
            answer["exchanges"][scope]
                .as_array()
                .into_iter()
                .flatten()
                .map(|id| id.as_str().unwrap().to_owned())
                .collect()
        };
        let first = send(
            &mut store,
            json!({"op":"exchanges_forget","person":minh,"about":[["coffee"]]}),
        );
        let second = send(
            &mut store,
            json!({"op":"exchanges_forget","person":lan,"about":[["tea"]]}),
        );
        // A small forget between keeps no rest and replaces none.
        send(
            &mut store,
            json!({"op":"append_linked","person":minh,"at_unix_ms":NOW,"heard":"juice","said":"ok","source_ids":[]}),
        );
        let small = send(&mut store, json!({"op":"forget_last","person":minh}));
        assert!(small.get("exchanges_token").is_none(), "{small}");
        let (a, b) = (
            first["exchanges_token"].as_str().unwrap().to_owned(),
            second["exchanges_token"].as_str().unwrap().to_owned(),
        );
        assert_ne!(a, b);
        // Paged in the other order: each token gives only its own forget's.
        let page_b = send(&mut store, json!({"op":"forgot_exchanges","token":b}));
        assert_eq!(page_b["more"], false, "{page_b}");
        assert!(ids(&page_b, minh).is_empty());
        let page_a = send(&mut store, json!({"op":"forgot_exchanges","token":a}));
        assert!(ids(&page_a, lan).is_empty());
        for (told, page, scope) in [(&first, &page_a, minh), (&second, &page_b, lan)] {
            let mut all = ids(told, scope);
            all.extend(ids(page, scope));
            all.sort_unstable();
            all.dedup();
            assert_eq!(all.len(), 250, "{scope}");
        }
        // No token, a paged-out one: refused.
        for line in [
            json!({"op":"forgot_exchanges"}),
            json!({"op":"forgot_exchanges","token":a}),
        ] {
            let refused = send(&mut store, line);
            assert_eq!(refused["error"], "rest_gone", "{refused}");
        }
        // A token given before a restart never names a rest kept after.
        for n in 0..150 {
            send(
                &mut store,
                json!({"op":"append_linked","person":minh,"at_unix_ms":NOW,"heard":format!("milk {n}"),"said":"ok","source_ids":[]}),
            );
        }
        let before = send(
            &mut store,
            json!({"op":"exchanges_forget","person":minh,"about":[["milk"]]}),
        );
        let stale = before["exchanges_token"].as_str().unwrap().to_owned();
        drop(store);
        // Reopened (as after a restart), its rest is given a token of its
        // own, and the old one names nothing.
        let mut store = scratch.open();
        for n in 0..150 {
            send(
                &mut store,
                json!({"op":"append_linked","person":lan,"at_unix_ms":NOW,"heard":format!("soda {n}"),"said":"ok","source_ids":[]}),
            );
        }
        let after = send(
            &mut store,
            json!({"op":"exchanges_forget","person":lan,"about":[["soda"]]}),
        );
        let fresh = after["exchanges_token"].as_str().unwrap().to_owned();
        assert_ne!(fresh, stale);
        drop(store);
        // Two opens, each at its first rest (the same count), never give
        // one token: the base is each open's own.
        let one_rest = || {
            vec![crate::days::Forgot {
                scope: "everyone".into(),
                id: 1,
                turn: pai_msgs::history_turn_id("0a1b2c3d", "everyone", 1),
            }]
        };
        let first = scratch.open().keep_forgot_rest(one_rest()).unwrap();
        let mut store = scratch.open();
        let second = store.keep_forgot_rest(one_rest()).unwrap();
        assert_ne!(first, second);
        let refused = send(&mut store, json!({"op":"forgot_exchanges","token":first}));
        assert_eq!(refused["error"], "rest_gone", "{refused}");
        let paged = send(&mut store, json!({"op":"forgot_exchanges","token":second}));
        assert_eq!(paged["ok"], true, "{paged}");
    }

    /// Past [`crate::days::FORGOT_RESTS_KEPT`] rests waiting, the oldest is
    /// let go: its token is refused, the newest still pages.
    #[test]
    fn the_oldest_rest_goes_past_the_bound() {
        let (_scratch, mut store) = Scratch::new("forgot-bound");
        let forgot = |n: u64| crate::days::Forgot {
            scope: "everyone".into(),
            id: n,
            turn: pai_msgs::history_turn_id("0a1b2c3d", "everyone", n),
        };
        let tokens: Vec<String> = (0..=crate::days::FORGOT_RESTS_KEPT as u64)
            .map(|n| store.keep_forgot_rest(vec![forgot(n)]).unwrap())
            .collect();
        assert!(store.forgot_page(&tokens[0], 10).is_none());
        let (page, more) = store.forgot_page(tokens.last().unwrap(), 10).unwrap();
        assert_eq!((page.len(), more), (1, false));
        assert!(store.keep_forgot_rest(Vec::new()).is_none());
    }

    /// #7771 (the first builder's P1 on #7935): a forget of more
    /// exchanges than one answer names tells them all, the rest paged by
    /// `forgot_exchanges`, never cut into a delete of more; a known
    /// person's forget everything tells the room's lines it took, by id;
    /// the room's own forget everything tells its ids.
    #[test]
    fn every_removed_exchange_is_told_paged_past_one_answer() {
        let (_scratch, mut store) = Scratch::new("forgot-paged");
        let minh = "p-0123456789abcdef";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        for n in 0..600 {
            send(
                &mut store,
                json!({"op":"append_linked","person":minh,"at_unix_ms":NOW,"heard":format!("coffee {n}"),"said":"ok","source_ids":[]}),
            );
        }
        let first = send(
            &mut store,
            json!({"op":"exchanges_forget","person":minh,"about":[["coffee"]]}),
        );
        assert_eq!(first["removed"], 600, "{first}");
        assert_eq!(first["exchanges_more"], true);
        assert!(first.get("exchanges_cut").is_none());
        let mut ids: Vec<String> = first["exchanges"][minh]
            .as_array()
            .unwrap()
            .iter()
            .map(|id| id.as_str().unwrap().to_owned())
            .collect();
        assert_eq!(ids.len(), MOST_TOLD_EXCHANGES);
        let token = first["exchanges_token"].as_str().unwrap().to_owned();
        // A request between leaves the rest to page.
        send(&mut store, json!({"op":"status","person":minh}));
        let page = send(&mut store, json!({"op":"forgot_exchanges","token":token}));
        assert_eq!(page["more"], false, "{page}");
        ids.extend(
            page["exchanges"][minh]
                .as_array()
                .unwrap()
                .iter()
                .map(|id| id.as_str().unwrap().to_owned()),
        );
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 600);
        // Paged out, its token is gone.
        let empty = send(&mut store, json!({"op":"forgot_exchanges","token":token}));
        assert_eq!(empty["ok"], false, "{empty}");
        assert_eq!(empty["error"], "rest_gone");
        // The room's forget everything tells the room's ids.
        for n in 0..3 {
            send(
                &mut store,
                json!({"op":"append_linked","at_unix_ms":NOW,"heard":format!("tea {n}"),"said":"ok","source_ids":[]}),
            );
        }
        let room = send(&mut store, json!({"op":"forget_all"}));
        assert_eq!(
            room["exchanges"]["everyone"].as_array().unwrap().len(),
            3,
            "{room}"
        );
    }

    /// `PAI_MEMORY_ROLE` (the memory owner's design, 6 Nov): a known
    /// person's role is kept across a reopen of the store, read with their
    /// `session_open` only when it asks for `role`, replaced by a new one,
    /// ended by `role_end_session` and by `forget_all`, and never the room's or a
    /// rules scope's. Without `role` a session open answers as before.
    #[test]
    fn a_role_is_kept_until_ended_and_read_only_with_the_session_open() {
        let (scratch, mut store) = Scratch::new("role");
        let olivia = "p-0123456789abcdef";
        let tom = "p-fedcba9876543210";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let open = |store: &mut Days, person: &str, session: &str, role: bool| -> Value {
            let mut request =
                json!({"op":"session_open","person":person,"session":session,"max_bytes":1200});
            if role {
                request["role"] = json!(true);
            }
            send(store, request)
        };
        let first = open(&mut store, olivia, "s1", true);
        assert_eq!(first["role"], Value::Null);
        let og = first["snapshot"]["generation"].clone();
        let tg = open(&mut store, tom, "s1", true)["snapshot"]["generation"].clone();
        let set = send(
            &mut store,
            json!({"op":"role_set_session","person":olivia,"session":"s1","generation":og,"name":"Harry Potter"}),
        );
        assert_eq!(set, json!({"ok":true}));
        let set = send(
            &mut store,
            json!({"op":"role_set_session","person":tom,"session":"s1","generation":tg,"name":"Ron"}),
        );
        assert_eq!(set, json!({"ok":true}));
        // Off: the open is as before, with no role in it.
        let plain = open(&mut store, olivia, "s2", false);
        assert_eq!(plain["ok"], true, "{plain}");
        assert!(plain.get("role").is_none(), "{plain}");
        // Kept across a restart of the memory, each person's own.
        drop(store);
        let mut store = scratch.open();
        assert_eq!(open(&mut store, olivia, "s3", true)["role"], "Harry Potter");
        assert_eq!(open(&mut store, tom, "s3", true)["role"], "Ron");
        assert_eq!(
            send(
                &mut store,
                json!({"op":"session_open","session":"s3","max_bytes":1200,"role":true})
            )["role"],
            Value::Null
        );
        // A new one replaces theirs.
        send(
            &mut store,
            json!({"op":"role_set_session","person":olivia,"session":"s1","generation":og,"name":"Hermione"}),
        );
        assert_eq!(open(&mut store, olivia, "s4", true)["role"], "Hermione");
        // Ended: gone, and a second end says none was there.
        let ended = send(
            &mut store,
            json!({"op":"role_end_session","person":olivia,"session":"s1","generation":og}),
        );
        assert_eq!(ended, json!({"ok":true,"ended":true}));
        assert_eq!(open(&mut store, olivia, "s5", true)["role"], Value::Null);
        let ended = send(
            &mut store,
            json!({"op":"role_end_session","person":olivia,"session":"s1","generation":og}),
        );
        assert_eq!(ended, json!({"ok":true,"ended":false}));
        // Forget everything takes it too.
        send(&mut store, json!({"op":"forget_all","person":tom}));
        assert_eq!(open(&mut store, tom, "s6", true)["role"], Value::Null);
        // Never the room's, a rules scope's, nor an empty name.
        for person in [None, Some("r-0123456789abcdef")] {
            let mut request = json!({"op":"role_set_session","person":null,"session":"s1","generation":0,"name":"Harry"});
            if let Some(person) = person {
                request["person"] = json!(person);
            }
            let refused = send(&mut store, request);
            assert_eq!(refused["error"], "bad_person", "{refused}");
        }
        let refused = send(
            &mut store,
            json!({"op":"role_set_session","person":olivia,"session":"s1","generation":og,"name":" .. "}),
        );
        assert_eq!(refused["error"], "empty", "{refused}");
    }

    #[test]
    fn forgetting_an_empty_person_fences_a_reopened_session_name() {
        let (_scratch, mut store) = Scratch::new("role-empty-forget");
        let person = Person::new("p-0123456789abcdef").unwrap();
        let old = store.session_open(&person, "reused", 1200).unwrap();
        store.forget_person(&person).unwrap();
        store.session_close(&person, "reused").unwrap();
        let new = store.session_open(&person, "reused", 1200).unwrap();
        assert_eq!(new.generation, old.generation + 1);
        assert!(
            store
                .role_set_session(&person, "reused", old.generation, "Stale")
                .is_err()
        );
        assert_eq!(store.role(&person).unwrap(), None);
        store
            .role_set_session(&person, "reused", new.generation, "Fresh")
            .unwrap();
        assert_eq!(store.role(&person).unwrap().as_deref(), Some("Fresh"));
    }

    #[test]
    fn role_sessions_refuse_deleted_closed_wrong_and_legacy_writes() {
        let (_scratch, mut store) = Scratch::new("role-session-fence");
        let p = "p-0123456789abcdef";
        let other = "p-fedcba9876543210";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let open = |store: &mut Days, session: &str| -> Value {
            send(
                store,
                json!({"op":"session_open","person":p,"session":session}),
            )["snapshot"]["generation"]
                .clone()
        };
        for (index, forget) in ["forget_person", "forget_all", "all"]
            .into_iter()
            .enumerate()
        {
            let session = format!("old-{index}");
            let generation = open(&mut store, &session);
            let set = json!({"op":"role_set_session","person":p,"session":session,"generation":generation,"name":"Harry"});
            assert_eq!(send(&mut store, set.clone())["ok"], true);
            let deletion = if forget == "all" {
                json!({"op":"forget_all","person":null})
            } else {
                json!({"op":forget,"person":p})
            };
            assert_eq!(send(&mut store, deletion)["ok"], true);
            let stale = send(&mut store, set);
            assert_ne!(stale["ok"], true, "{forget}: {stale}");
            let fresh = format!("fresh-{index}");
            let current = open(&mut store, &fresh);
            assert_eq!(
                send(
                    &mut store,
                    json!({"op":"session_open","person":p,"session":fresh,"role":true})
                )["role"],
                Value::Null
            );
            assert_eq!(
                send(
                    &mut store,
                    json!({"op":"role_set_session","person":p,"session":fresh,"generation":current,"name":"Sherlock"})
                )["ok"],
                true
            );
            assert_ne!(
                send(
                    &mut store,
                    json!({"op":"role_end_session","person":p,"session":session,"generation":generation})
                )["ok"],
                true
            );
            assert_eq!(
                send(
                    &mut store,
                    json!({"op":"session_open","person":p,"session":fresh,"role":true})
                )["role"],
                "Sherlock"
            );
        }
        let generation = open(&mut store, "closing");
        for request in [
            json!({"op":"role_set_session","person":other,"session":"closing","generation":generation,"name":"Harry"}),
            json!({"op":"role_set_session","person":p,"session":"closing","generation":u64::MAX,"name":"Harry"}),
            json!({"op":"role_set_session","person":p,"session":"missing","generation":generation,"name":"Harry"}),
            json!({"op":"role_set","person":p,"name":"Harry"}),
            json!({"op":"role_end","person":p}),
        ] {
            assert_ne!(send(&mut store, request)["ok"], true);
        }
        assert_eq!(
            send(
                &mut store,
                json!({"op":"session_close","person":p,"session":"closing"})
            )["ok"],
            true
        );
        assert_ne!(
            send(
                &mut store,
                json!({"op":"role_set_session","person":p,"session":"closing","generation":generation,"name":"Harry"})
            )["ok"],
            true
        );
    }

    #[test]
    fn search_returns_the_day_attached_to_a_dated_fact() {
        let (_scratch, mut store) = Scratch::new("search-event-day");
        let person = "p-0123456789abcdef";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let kept = send(
            &mut store,
            json!({"op":"remember","person":person,"at_unix_ms":NOW,"text":"Sister's wedding is on Saturday","on":"2026-10-17"}),
        );
        assert_eq!(kept["ok"], true, "{kept}");
        let found = send(
            &mut store,
            json!({"op":"search","person":person,"query":"wedding"}),
        );
        assert_eq!(found["ok"], true, "{found}");
        assert_eq!(found["entries"][0]["id"], kept["id"]);
        assert_eq!(found["entries"][0]["on"], "2026-10-17");
    }

    /// #3987: the kept list carries a kept thing's day as search does, and
    /// none on an undated one, so the voice tells the day apart from when
    /// it was said.
    #[test]
    fn kept_returns_the_day_attached_to_a_dated_fact() {
        let (_scratch, mut store) = Scratch::new("kept-event-day");
        let person = "p-0123456789abcdef";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let dated = send(
            &mut store,
            json!({"op":"remember","person":person,"at_unix_ms":NOW,"text":"My dentist appointment is on Friday","on":"2026-10-16"}),
        );
        let plain = send(
            &mut store,
            json!({"op":"remember","person":person,"at_unix_ms":NOW,"text":"I take my coffee black"}),
        );
        let kept = send(&mut store, json!({"op":"kept","person":person}));
        assert_eq!(kept["ok"], true, "{kept}");
        let entries = kept["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 2, "{kept}");
        let of = |id: &Value| entries.iter().find(|entry| entry["id"] == *id).unwrap();
        assert_eq!(of(&dated["id"])["on"], "2026-10-16");
        assert!(of(&plain["id"]).get("on").is_none(), "{kept}");
    }

    /// #9773: a search with `also` journals counts only, never a word;
    /// none without it.
    #[test]
    fn a_search_with_also_journals_counts_only() {
        let took = std::time::Duration::from_millis(12);
        assert_eq!(also_journal("breakfast", &[], 3, took), None);
        let also = ["porridge oats".to_owned(), "breakfast".to_owned()];
        let line = also_journal("breakfast", &also, 3, took).unwrap();
        assert_eq!(
            line,
            "pai-memory: recall also: 2 other phrasings, 3 terms, 3 entries, search in 12 ms"
        );
        assert!(!line.contains("porridge") && !line.contains("breakfast"));
    }

    /// #10529: every `also` word is searched, however many and however long:
    /// a 4th word and one over 60 bytes each find the line only they match
    /// (no count of 3, no byte cut).
    #[test]
    fn every_other_word_is_searched_whatever_its_count_or_length() {
        let (_scratch, mut store) = Scratch::new("search-also-all");
        let person = "p-0123456789abcdef";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let long = "the marmalade jar on the very top shelf of the old pantry cupboard";
        assert!(long.len() > 60);
        let mut ids = vec![];
        for (n, text) in [
            "I have porridge every morning",
            "The oats are in the cupboard",
            "Muesli is for Sundays",
            "Toast with butter on weekdays",
            "We keep the marmalade jar there",
        ]
        .into_iter()
        .enumerate()
        {
            let kept = send(
                &mut store,
                json!({"op":"remember","person":person,"at_unix_ms":NOW + n as u64,"text":text}),
            );
            ids.push(kept["id"].as_u64().unwrap());
        }
        let found = send(
            &mut store,
            json!({"op":"search","person":person,"query":"breakfast",
                "also":["porridge", "oats", "muesli", "toast", long],
                "limit":10,"max_bytes":4096}),
        );
        assert_eq!(found["ok"], true, "{found}");
        let mut got: Vec<u64> = found["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["id"].as_u64().unwrap())
            .collect();
        got.sort_unstable();
        ids.sort_unstable();
        assert_eq!(got, ids, "{found}");
    }

    /// #9773: a search's `also` finds what only another word for it
    /// matches, in the asker's own scope alone, within the same limit and
    /// bytes; none or an empty one answers exactly as before.
    #[test]
    fn a_searchs_other_words_find_more_of_the_same_scope_only() {
        let (_scratch, mut store) = Scratch::new("search-also");
        let (person, other) = ("p-0123456789abcdef", "p-fedcba9876543210");
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let mut keep = |who: Option<&str>, n: u64, text: &str| {
            let mut asked = json!({"op":"remember","at_unix_ms":NOW+n,"text":text});
            if let Some(who) = who {
                asked["person"] = json!(who);
            }
            send(&mut store, asked)["id"].as_u64().unwrap()
        };
        let late = keep(Some(person), 1, "Breakfast was late on Monday");
        let porridge = keep(Some(person), 2, "I have porridge with honey every morning");
        let oats = keep(Some(person), 3, "The oats are in the top cupboard");
        keep(Some(other), 4, "Porridge is not for me");
        keep(None, 5, "The porridge pot is in the sink");
        let ids = |found: &Value| -> Vec<u64> {
            assert_eq!(found["ok"], true, "{found}");
            found["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e["id"].as_u64().unwrap())
                .collect()
        };
        let search = |also: Value, limit: u64, max_bytes: u64| {
            let mut asked = json!({"op":"search","person":person,"query":"breakfast","limit":limit,"max_bytes":max_bytes});
            if !also.is_null() {
                asked["also"] = also;
            }
            asked
        };
        // Off: the query's words alone, and an empty `also` is the same.
        let plain = send(&mut store, search(Value::Null, 6, 2400));
        assert_eq!(ids(&plain), [late]);
        assert_eq!(send(&mut store, search(json!([]), 6, 2400)), plain);
        assert_eq!(send(&mut store, search(json!(["  ", ""]), 6, 2400)), plain);
        // On: what only an alternate matches, theirs only.
        let found = ids(&send(
            &mut store,
            search(json!(["porridge", "oats"]), 6, 2400),
        ));
        let mut sorted = found.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, [late, porridge, oats], "{found:?}");
        // A tie at the top goes to the query's own hit, never to a newer
        // line only an alternate found (RL's P3 on #9923).
        assert_eq!(
            ids(&send(
                &mut store,
                search(json!(["porridge", "oats"]), 1, 2400)
            )),
            [late]
        );
        // The limit and the bytes held.
        assert_eq!(
            ids(&send(
                &mut store,
                search(json!(["porridge", "oats"]), 2, 2400)
            ))
            .len(),
            2
        );
        let small = ids(&send(
            &mut store,
            search(json!(["porridge", "oats"]), 6, 70),
        ));
        assert!(small.len() < 3 && !small.is_empty(), "{small:?}");
        // The room's scope finds the room's line, never the person's.
        let room = send(
            &mut store,
            json!({"op":"search","query":"breakfast","also":["porridge"],"limit":6,"max_bytes":2400}),
        );
        assert_eq!(room["entries"].as_array().unwrap().len(), 1, "{room}");
        assert!(
            room["entries"][0]["text"].as_str().unwrap().contains("pot"),
            "{room}"
        );
    }

    /// #3987: a recall, legacy or with #2176's fields, carries a kept
    /// thing's day as `kept` does, and none on an undated one.
    #[test]
    fn recall_returns_the_day_attached_to_a_dated_fact() {
        let (_scratch, mut store) = Scratch::new("recall-event-day");
        let person = "p-0123456789abcdef";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let dated = send(
            &mut store,
            json!({"op":"remember","person":person,"at_unix_ms":NOW,"text":"My dentist appointment is on Friday","on":"2026-10-16"}),
        );
        let plain = send(
            &mut store,
            json!({"op":"remember","person":person,"at_unix_ms":NOW,"text":"The dentist is on Main Street"}),
        );
        for request in [
            json!({"op":"recall","person":person,"query":"dentist"}),
            json!({"op":"recall","person":person,"query":"dentist","recall_v2":true}),
        ] {
            let found = send(&mut store, request.clone());
            assert_eq!(found["ok"], true, "{request} {found}");
            let entries = found["entries"].as_array().unwrap();
            assert_eq!(entries.len(), 2, "{request} {found}");
            let of = |id: &Value| entries.iter().find(|entry| entry["id"] == *id).unwrap();
            assert_eq!(of(&dated["id"])["on"], "2026-10-16", "{request}");
            assert!(of(&plain["id"]).get("on").is_none(), "{request} {found}");
        }
    }

    /// #3987 with #3627: a bounded span keeps the event day on its kept
    /// entry while also saying that more matched than it returned.
    #[test]
    fn a_spanned_recall_keeps_both_the_event_day_and_more() {
        let (_scratch, mut store) = Scratch::new("span-event-day-more");
        let person = "p-0123456789abcdef";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let dated = send(
            &mut store,
            json!({"op":"remember","person":person,"at_unix_ms":NOW,"text":"Dentist appointment on Friday","on":"2026-10-16"}),
        );
        assert_eq!(dated["ok"], true, "{dated}");
        for n in 0..2 {
            let exchange = send(
                &mut store,
                json!({"op":"append","person":person,"at_unix_ms":NOW+n+1,"heard":format!("unrelated talk {n}"),"said":"okay"}),
            );
            assert_eq!(exchange["ok"], true, "{exchange}");
        }
        let found = send(
            &mut store,
            json!({"op":"recall","person":person,"day_from":"2026-10-08","day_to":"2026-10-13","recall_v2":true,"limit":1}),
        );
        assert_eq!(found["ok"], true, "{found}");
        assert_eq!(found["more"], true, "{found}");
        assert_eq!(found["entries"].as_array().unwrap().len(), 1, "{found}");
        assert_eq!(found["entries"][0]["id"], dated["id"], "{found}");
        assert_eq!(found["entries"][0]["on"], "2026-10-16", "{found}");
    }

    /// #3987: a session's note gives a dated fact its day, and an undated
    /// one none, so a session opened after a restart is told the day too.
    #[test]
    fn a_session_note_gives_a_dated_fact_its_day() {
        let (_scratch, mut store) = Scratch::new("note-event-day");
        let person = "p-0123456789abcdef";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let dated = send(
            &mut store,
            json!({"op":"remember","person":person,"at_unix_ms":NOW,"text":"My dentist appointment is on Friday","on":"2026-10-16"}),
        );
        let plain = send(
            &mut store,
            json!({"op":"remember","person":person,"at_unix_ms":NOW,"text":"I take my coffee black"}),
        );
        let opened = send(
            &mut store,
            json!({"op":"session_open","person":person,"session":"s-1","max_bytes":4096}),
        );
        assert_eq!(opened["ok"], true, "{opened}");
        let note: Value =
            serde_json::from_str(opened["snapshot"]["note"].as_str().unwrap()).unwrap();
        let facts = note["facts"].as_array().unwrap();
        assert_eq!(facts.len(), 2, "{note}");
        let of = |id: &Value| facts.iter().find(|fact| fact["id"] == *id).unwrap();
        assert_eq!(of(&dated["id"])["on"], "2026-10-16");
        assert!(of(&plain["id"]).get("on").is_none(), "{note}");
    }

    /// #3613 on the wire: `forget` with `selective:true` takes an unlinked
    /// copy of the fact; without the field (an older voice) it stays, as
    /// before.
    #[test]
    fn forget_is_selective_only_when_the_request_says_so() {
        for selective in [false, true] {
            let (_scratch, mut store) = Scratch::new(&format!("forget-selective-{selective}"));
            let person = "p-0123456789abcdef";
            let send = |store: &mut Days, request: Value| -> Value {
                serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line)
                    .unwrap()
            };
            let kept = send(
                &mut store,
                json!({"op":"remember","person":person,"at_unix_ms":NOW,"text":"My favourite colour is teal"}),
            );
            let copy = send(
                &mut store,
                json!({"op":"append","person":person,"at_unix_ms":NOW+1,"heard":"my favourite colour is teal","said":"Noted"}),
            );
            let mut forget = json!({"op":"forget","person":person,"id":kept["id"]});
            if selective {
                forget["selective"] = json!(true);
            }
            let forgotten = send(&mut store, forget);
            assert_eq!(forgotten["ok"], true, "{forgotten}");
            assert_eq!(
                forgotten["removed"],
                if selective { 2 } else { 1 },
                "{forgotten}"
            );
            assert_eq!(
                store
                    .record(&Person::new(person).unwrap(), copy["id"].as_u64().unwrap())
                    .unwrap()
                    .is_none(),
                selective
            );
        }
    }

    /// The first builder's question on #8260 (06:25, 22 Nov): a kept thing
    /// with "said" in it, forgotten by id with the selective rule, leaves an
    /// unrelated turn of theirs that only shares "said" with it (unlinked,
    /// not a copy: it lacks the kept thing's other words), and a forget of
    /// their exchanges about the line's subject leaves it too.
    #[test]
    fn a_forget_by_id_of_a_kept_said_leaves_an_unrelated_said_turn() {
        let (_scratch, mut store) = Scratch::new("forget-said-unrelated");
        let person = "p-0123456789abcdef";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let kept = send(
            &mut store,
            json!({"op":"remember","person":person,"at_unix_ms":NOW,"text":"Ossa said the bicycle lock code is 4512"}),
        );
        let unrelated = send(
            &mut store,
            json!({"op":"append","person":person,"at_unix_ms":NOW+1,"heard":"I said hello to the neighbour this morning","said":"That's kind of you."}),
        );
        let forgotten = send(
            &mut store,
            json!({"op":"forget","person":person,"id":kept["id"],"selective":true}),
        );
        assert_eq!(forgotten["ok"], true, "{forgotten}");
        assert_eq!(forgotten["removed"], 1, "{forgotten}");
        let turns = send(
            &mut store,
            json!({"op":"exchanges_forget","person":person,"about":[["bicycle"]]}),
        );
        assert_eq!(turns["ok"], true, "{turns}");
        assert_eq!(turns["removed"], 0, "{turns}");
        assert!(
            store
                .record(
                    &Person::new(person).unwrap(),
                    unrelated["id"].as_u64().unwrap()
                )
                .unwrap()
                .is_some(),
            "the unrelated turn with \"said\" stays"
        );
    }

    #[test]
    fn a_broad_day_span_keeps_older_kept_facts_among_recent_exchanges() {
        let (_scratch, mut store) = Scratch::new("span-kept-priority");
        let person = "p-0123456789abcdef";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let old = send(
            &mut store,
            json!({"op":"remember","person":person,"at_unix_ms":NOW-5*86_400_000,"text":"works at a bakery"}),
        );
        assert_eq!(old["ok"], true);
        for n in 0..10 {
            let added = send(
                &mut store,
                json!({"op":"append","person":person,"at_unix_ms":NOW+n,"heard":format!("today's unrelated update {n}"),"said":"okay"}),
            );
            assert_eq!(added["ok"], true, "{added}");
        }
        let found = send(
            &mut store,
            json!({"op":"recall","person":person,"day_from":"2026-10-08","day_to":"2026-10-13","recall_v2":true,"limit":6}),
        );
        assert_eq!(found["ok"], true, "{found}");
        assert!(
            found["entries"]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| entry["id"] == old["id"]),
            "{found}"
        );
    }

    /// #3627 (the reviewer-lead's P2): a span's answer says `more` exactly,
    /// when there was one past its `limit` or its `max_bytes` left one out,
    /// and not when it gave all; a search says it too.
    #[test]
    fn a_span_answer_says_when_there_is_more_than_it_gives() {
        let (_scratch, mut store) = Scratch::new("span-more");
        let person = "p-0123456789abcdef";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        for n in 0..3 {
            let added = send(
                &mut store,
                json!({"op":"append","person":person,"at_unix_ms":NOW+n,"heard":format!("the coffee update {n}"),"said":"okay"}),
            );
            assert_eq!(added["ok"], true, "{added}");
        }
        let span = |limit: u64, max_bytes: u64| json!({"op":"recall","person":person,"day_from":"2026-10-08","day_to":"2026-10-13","recall_v2":true,"limit":limit,"max_bytes":max_bytes});
        for (limit, max_bytes, given, more) in [
            (3, 4096, 3, false),
            (2, 4096, 2, true),
            (6, 30, 1, true),
            (6, 4096, 3, false),
        ] {
            let found = send(&mut store, span(limit, max_bytes));
            assert_eq!(found["ok"], true, "{found}");
            assert_eq!(found["entries"].as_array().unwrap().len(), given, "{found}");
            assert_eq!(found["more"], more, "{limit} {max_bytes}: {found}");
        }
        let searched = send(
            &mut store,
            json!({"op":"search","person":person,"query":"coffee","limit":2,"day_from":"2026-10-08","day_to":"2026-10-13"}),
        );
        assert_eq!(searched["more"], true, "{searched}");
        // No span: no `more`, the answer as it was.
        let plain = send(
            &mut store,
            json!({"op":"search","person":person,"query":"coffee","limit":2}),
        );
        assert!(plain.get("more").is_none(), "{plain}");
    }

    /// `memory/forgot` (#2467's follow-up): only a `forget_all` that was
    /// done says whose: one person's id, "everyone" when unsaid, every
    /// person's for `null`. A refused one, and every other op, says nothing.
    #[test]
    fn only_a_forget_all_that_was_done_says_whose() {
        let (_scratch, mut store) = Scratch::new("forgot");
        let forgot = |store: &mut _, line: serde_json::Value| {
            answer(store, line.to_string().as_bytes(), NOW_MS).forgot
        };
        assert_eq!(
            forgot(
                &mut store,
                json!({"op":"forget_all","person":"p-0123456789abcdef"})
            ),
            Some(Forgot::One("p-0123456789abcdef".into()))
        );
        assert_eq!(
            forgot(&mut store, json!({"op":"forget_all"})),
            Some(Forgot::One("everyone".into()))
        );
        assert_eq!(
            forgot(&mut store, json!({"op":"forget_all","person":null})),
            Some(Forgot::Every)
        );
        assert_eq!(
            forgot(&mut store, json!({"op":"forget_all","person":"NOT AN ID"})),
            None
        );
        assert_eq!(
            forgot(
                &mut store,
                json!({"op":"forget_last","person":"p-0123456789abcdef"})
            ),
            None
        );
        assert_eq!(
            forgot(&mut store, json!({"op":"status","person":null})),
            None
        );
        // #2849: the room's lines a person said are not all of anyone's.
        assert_eq!(
            forgot(
                &mut store,
                json!({"op":"forget_said","speaker":"p-0123456789abcdef"})
            ),
            None
        );
    }

    /// `forget_person` (the app's removal of a person): done, it says the
    /// person's `p-` id, its rules scope not told apart; refused, nothing.
    /// Only a `p-` id is taken, never the room, an `r-` scope or every
    /// person, and its answer is counts only.
    #[test]
    fn a_forget_person_that_was_done_says_whose_and_takes_only_a_known_persons_id() {
        let (_scratch, mut store) = Scratch::new("forget-person");
        let p1 = "p-0123456789abcdef";
        for line in [
            json!({"op":"remember","person":p1,"at_unix_ms":NOW_MS,"text":"tea"}),
            json!({"op":"remember","person":"r-0123456789abcdef","at_unix_ms":NOW_MS,"text":"[quiet] hush"}),
        ] {
            let said = answer(&mut store, line.to_string().as_bytes(), NOW_MS).line;
            let said: serde_json::Value = serde_json::from_str(&said).unwrap();
            assert_eq!(said["ok"], true, "{said}");
        }
        let done = answer(
            &mut store,
            json!({"op":"forget_person","person":p1})
                .to_string()
                .as_bytes(),
            NOW_MS,
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&done.line).unwrap(),
            json!({"ok":true,"removed":1,"rules":1})
        );
        assert_eq!(done.forgot, Some(Forgot::One(p1.into())));
        assert!(!done.log.contains("tea") && !done.log.contains("hush"));
        for refused in [
            json!({"op":"forget_person"}),
            json!({"op":"forget_person","person":null}),
            json!({"op":"forget_person","person":"everyone"}),
            json!({"op":"forget_person","person":"r-0123456789abcdef"}),
            json!({"op":"forget_person","person":"mai"}),
            json!({"op":"forget_person","person":"NOT AN ID"}),
        ] {
            let said = answer(&mut store, refused.to_string().as_bytes(), NOW_MS);
            assert!(
                said.line.contains(r#""error":"bad_person""#),
                "{refused}: {}",
                said.line
            );
            assert_eq!(said.forgot, None, "{refused}");
        }
    }

    #[test]
    fn only_successful_additions_report_write_evidence_without_changing_the_wire_or_log() {
        let (_scratch, mut store) = Scratch::new("answer-metadata");
        for (request, id) in [
            (json!({"op":"append","at_unix_ms":NOW,"heard":"hello"}), 1),
            (json!({"op":"remember","at_unix_ms":NOW,"text":"coffee"}), 2),
            (
                json!({"op":"append_linked","at_unix_ms":NOW,"heard":"again","source_ids":[1]}),
                3,
            ),
        ] {
            let answer = answer(&mut store, request.to_string().as_bytes(), NOW);
            assert!(answer.wrote, "{}", answer.line);
            assert!(!answer.storage_fault);
            assert_eq!(answer.line, json!({"ok":true,"id":id}).to_string());
            assert_eq!(
                answer.log,
                format!(
                    "{} person=everyone ok entries=0",
                    request["op"].as_str().unwrap()
                )
            );
        }
        for request in [
            json!({"op":"kept"}),
            json!({"op":"recall"}),
            json!({"op":"status"}),
            json!({"op":"search","query":"hello"}),
            json!({"op":"session_open","session":"first"}),
            json!({"op":"session_close","session":"first"}),
            json!({"op":"conversation_end","conversation":"talk","source_ids":[1]}),
            json!({"op":"forget_last"}),
            json!({"op":"forget_all"}),
            json!({"op":"forget_last"}),
            json!({"op":"forget","id":999}),
        ] {
            let answer = answer(&mut store, request.to_string().as_bytes(), NOW);
            assert!(!answer.wrote, "{request}");
            assert!(!answer.storage_fault, "{request}: {}", answer.line);
            let response: Value = serde_json::from_str(&answer.line).unwrap();
            assert_eq!(response["ok"], true, "{request}: {}", answer.line);
            assert!(response.get("wrote").is_none());
            assert!(response.get("storage_fault").is_none());
        }
    }

    /// #2176, `PAI_MEMORY_REMEMBER_ONCE`: with `once`, what this person
    /// already keeps, active and the same words ignoring case, spacing and
    /// a final punctuation mark, is that kept thing, and nothing is written.
    /// Anything else is kept as before.
    #[test]
    fn a_remember_once_the_same_person_already_keeps_word_for_word_is_that_kept_thing() {
        let (_scratch, mut store) = Scratch::new("remember-once");
        const MAI: &str = "p-0123456789abcdef";
        let mut ask = |request: Value| {
            let answer = answer(&mut store, request.to_string().as_bytes(), NOW);
            let line: Value = serde_json::from_str(&answer.line).unwrap();
            assert_eq!(line["ok"], true, "{line}");
            (line, answer.wrote)
        };
        let once = |text: &str, person: &str| json!({"op":"remember","person":person,"at_unix_ms":NOW,"text":text,"once":true});
        let (first, wrote) = ask(once("Takes her coffee black.", MAI));
        assert_eq!(first, json!({"ok":true,"id":1}));
        assert!(wrote);
        // Word for word, then differing only by case, space and the stop.
        for text in ["Takes her coffee black.", "  takes HER   coffee black "] {
            let (again, wrote) = ask(once(text, MAI));
            assert_eq!(again, json!({"ok":true,"id":1,"existing":true}), "{text}");
            assert!(!wrote, "{text}");
        }
        // Another text, and the same text of someone else: kept anew.
        assert_eq!(ask(once("takes her tea black", MAI)).0["id"], 2);
        assert_eq!(
            ask(once("Takes her coffee black.", "everyone")).0,
            json!({"ok":true,"id":1})
        );
        let kept = |store: &Days, person: &str| {
            store
                .kept(&Person::new(person).unwrap(), 16384)
                .unwrap()
                .len()
        };
        assert_eq!(kept(&store, MAI), 2);
        assert_eq!(kept(&store, "everyone"), 1);
        let line = |store: &mut Days, request: Value| {
            answer(store, request.to_string().as_bytes(), NOW).line
        };
        // Forgotten, it is kept anew (one no longer active: `days`'s test).
        store.forget(&Person::new(MAI).unwrap(), 1).unwrap();
        let fresh = line(&mut store, once("takes her coffee black", MAI));
        assert_eq!(fresh, json!({"ok":true,"id":3}).to_string());
        // Without `once`, the same text twice is two kept things, as before.
        for id in [4, 5] {
            let request =
                json!({"op":"remember","person":MAI,"at_unix_ms":NOW,"text":"takes her tea black"});
            assert_eq!(
                line(&mut store, request),
                json!({"ok":true,"id":id}).to_string()
            );
        }
    }

    /// #2510, `PAI_MEMORY_REPLACES`: a correction replaces a kept thing
    /// by link, only one of this person's, kept, active, not newer and
    /// shown this session; each refusal says why and writes nothing. The
    /// old one is then only history, and forgetting either removes both.
    #[test]
    fn a_correction_replaces_a_kept_thing_this_session_was_shown_by_link() {
        const MAI: &str = "p-0123456789abcdef";
        const BEN: &str = "p-fedcba9876543210";
        let violet = json!({"op":"remember","person":MAI,"at_unix_ms":NOW,"text":"Her favourite colour is violet."});
        let green = |person: &str, at: u64, replaces: u64, shown: Value| json!({"op":"remember","person":person,"at_unix_ms":at,"text":"Her favourite colour is green.","replaces":replaces,"shown":shown});
        let colour =
            |history: bool| json!({"op":"search","person":MAI,"query":"colour","history":history});
        let ids = |line: &Value| -> Vec<u64> {
            line["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e["id"].as_u64().unwrap())
                .collect()
        };
        for forget_newer in [true, false] {
            let (_scratch, mut store) = Scratch::new(&format!("replaces-{forget_newer}"));
            let mut ask = |request: Value| {
                let answer = answer(&mut store, request.to_string().as_bytes(), NOW + 9);
                let line: Value = serde_json::from_str(&answer.line).unwrap();
                (line, answer.wrote, answer.log)
            };
            assert_eq!(ask(violet.clone()).0, json!({"ok":true,"id":1}));
            assert_eq!(
                ask(json!({"op":"append","person":MAI,"at_unix_ms":NOW,"heard":"hello"})).0["id"],
                2
            );
            let mai = ask(json!({"op":"status","person":MAI})).0;
            for (request, reason) in [
                (green(MAI, NOW + 1, 1, json!([])), "not_shown"),
                (green(MAI, NOW + 1, 1, json!([2])), "not_shown"),
                (green(BEN, NOW + 1, 1, json!([1])), "unknown"),
                (green(MAI, NOW + 1, 9, json!([9])), "unknown"),
                (green(MAI, NOW + 1, 2, json!([2])), "not_kept"),
                (green(MAI, NOW - 1, 1, json!([1])), "not_older"),
            ] {
                let (line, wrote, log) = ask(request.clone());
                assert_eq!(line["error"], "refused", "{request}: {line}");
                assert_eq!(line["reason"], reason, "{request}: {line}");
                assert!(!wrote, "{request}");
                assert!(
                    log.ends_with(&format!("refused error=refused reason={reason}")),
                    "{log}"
                );
                assert_eq!(ask(json!({"op":"status","person":MAI})).0, mai, "{request}");
                assert_eq!(ids(&ask(colour(false)).0), [1], "{request}");
            }
            // Accepted: the new one, linked; the old one is only history.
            let (line, wrote, _) = ask(green(MAI, NOW + 1, 1, json!([2, 1])));
            assert_eq!(line, json!({"ok":true,"id":3,"replaced":1}));
            assert!(wrote);
            assert_eq!(ids(&ask(colour(false)).0), [3]);
            let mut both = ids(&ask(colour(true)).0);
            both.sort();
            assert_eq!(both, [1, 3]);
            // Take #4: with history, the replaced one says until when, the
            // newer version's time; the current one, and every one without
            // history, carries no `until_unix_ms`.
            let history = ask(colour(true)).0;
            for entry in history["entries"].as_array().unwrap() {
                match entry["id"].as_u64() {
                    Some(1) => assert_eq!(entry["until_unix_ms"], NOW + 1, "{history}"),
                    _ => assert!(entry.get("until_unix_ms").is_none(), "{history}"),
                }
            }
            let current = ask(colour(false)).0;
            assert!(current["entries"][0].get("until_unix_ms").is_none());
            let kept = ask(json!({"op":"kept","person":MAI})).0;
            assert_eq!(kept["entries"].as_array().unwrap().len(), 1, "{kept}");
            assert_eq!(kept["entries"][0]["id"], 3);
            // Replaced once, never again.
            let (line, wrote, _) = ask(green(MAI, NOW + 2, 1, json!([1])));
            assert_eq!(line["reason"], "inactive", "{line}");
            assert!(!wrote);
            let forgotten =
                ask(json!({"op":"forget","person":MAI,"id":if forget_newer {3} else {1}})).0;
            assert_eq!(forgotten["removed"], 2, "{forgotten}");
            assert!(ids(&ask(colour(true)).0).is_empty());
            assert!(
                ask(json!({"op":"kept","person":MAI})).0["entries"]
                    .as_array()
                    .unwrap()
                    .is_empty()
            );
        }
    }

    /// #2510 (reviewer-lead P3): `replaces` with `once` is a correction,
    /// never deduplicated against another kept thing in the same words; and
    /// a `replaces` that is no store id is refused with nothing written. In
    /// the very words of the kept thing it names, it is that kept thing said
    /// again (C81, 5 Nov), never a new version.
    #[test]
    fn a_correction_with_once_is_never_deduplicated_and_an_id_out_of_range_is_refused() {
        const MAI: &str = "p-0123456789abcdef";
        let (_scratch, mut store) = Scratch::new("replaces-once");
        let mut ask = |request: Value| {
            let answer = answer(&mut store, request.to_string().as_bytes(), NOW + 9);
            let line: Value = serde_json::from_str(&answer.line).unwrap();
            (line, answer.wrote)
        };
        let violet = "Her favourite colour is violet.";
        assert_eq!(
            ask(json!({"op":"remember","person":MAI,"at_unix_ms":NOW,"text":violet})).0,
            json!({"ok":true,"id":1})
        );
        let status = ask(json!({"op":"status","person":MAI})).0;
        for (replaces, error) in [
            (json!(0), "refused"),
            (json!(i64::MAX as u64 + 1), "refused"),
            (json!(u64::MAX), "refused"),
            (json!(-1), "bad_request"),
        ] {
            let (line, wrote) = ask(json!({"op":"remember","person":MAI,"at_unix_ms":NOW+1,
                "text":"Her favourite colour is green.","once":true,"replaces":replaces,"shown":[1]}));
            assert_eq!(line["ok"], false, "{replaces}: {line}");
            assert_eq!(line["error"], error, "{replaces}: {line}");
            assert!(!wrote, "{replaces}");
            assert_eq!(
                ask(json!({"op":"status","person":MAI})).0,
                status,
                "{replaces}"
            );
        }
        // The very words of the kept thing it names, once: that kept thing
        // said again (C81), no new version. Not shown, it is refused as any
        // correction is.
        let (line, _) = ask(json!({"op":"remember","person":MAI,"at_unix_ms":NOW+1,
            "text":"her favourite colour is  VIOLET","once":true,"replaces":1,"shown":[]}));
        assert_eq!(line["error"], "refused", "{line}");
        let (line, _) = ask(json!({"op":"remember","person":MAI,"at_unix_ms":NOW+1,
            "text":"her favourite colour is  VIOLET","once":true,"replaces":1,"shown":[1]}));
        assert_eq!(line, json!({"ok":true,"id":1,"existing":true}));
        let kept = ask(json!({"op":"kept","person":MAI})).0;
        assert_eq!(kept["entries"].as_array().unwrap().len(), 1, "{kept}");
        assert_eq!(kept["entries"][0]["id"], 1);
        // Without `once`, as before: a new version.
        let (line, wrote) = ask(json!({"op":"remember","person":MAI,"at_unix_ms":NOW+1,
            "text":violet,"replaces":1,"shown":[1]}));
        assert_eq!(line, json!({"ok":true,"id":2,"replaced":1}));
        assert!(wrote);
        // In the words of another kept thing, once: still a correction of
        // the one it names, never that other one.
        let teal = "Her favourite colour is teal.";
        assert_eq!(
            ask(json!({"op":"remember","person":MAI,"at_unix_ms":NOW+2,"text":teal})).0,
            json!({"ok":true,"id":3})
        );
        let (line, wrote) = ask(json!({"op":"remember","person":MAI,"at_unix_ms":NOW+3,
            "text":teal,"once":true,"replaces":2,"shown":[2,3]}));
        assert_eq!(line, json!({"ok":true,"id":4,"replaced":2}));
        assert!(wrote);
        // Without replaces, once finds the newest version.
        assert_eq!(
            ask(json!({"op":"remember","person":MAI,"at_unix_ms":NOW+4,"text":teal,"once":true})).0,
            json!({"ok":true,"id":3,"existing":true})
        );
    }

    /// #1693, step 2: an end whose evidence is over the pass's input bound
    /// (`tidy::MAX_INPUT_BYTES`) is refused with its own message, for the
    /// voice to count, and leaves no job behind.
    #[test]
    fn a_conversation_end_over_the_input_bound_is_refused_as_too_large() {
        let (_scratch, mut store) = Scratch::new("end-too-large");
        let words = "synthetic ".repeat(50);
        let mut ids = Vec::new();
        for _ in 0..64 {
            let line = json!({"op":"append","at_unix_ms":NOW,"heard":words,"said":words});
            let wrote: Value =
                serde_json::from_str(&answer(&mut store, line.to_string().as_bytes(), NOW).line)
                    .unwrap();
            ids.push(wrote["id"].as_u64().unwrap());
        }
        let request = json!({"op":"conversation_end","conversation":"long","source_ids":ids});
        let refused: Value =
            serde_json::from_str(&answer(&mut store, request.to_string().as_bytes(), NOW).line)
                .unwrap();
        assert_eq!(refused["ok"], false, "{refused}");
        assert_eq!(refused["error"], "bad_request");
        assert!(
            refused["message"]
                .as_str()
                .unwrap()
                .contains("exceeds 32 KiB"),
            "{refused}"
        );
        // Half of it fits, and is prepared as any end is.
        let request = json!({"op":"conversation_end","conversation":"half","source_ids":ids[..16]});
        let prepared: Value =
            serde_json::from_str(&answer(&mut store, request.to_string().as_bytes(), NOW).line)
                .unwrap();
        assert!(prepared["input"]["job"].is_string(), "{prepared}");
    }

    /// #2176 row 13 (the first builder, 18:20): a conversation's end that
    /// names an exchange this store no longer has (a forget since) goes on
    /// with the rest, prepared or submitted, rather than being refused; one
    /// with nothing left it has closes with nothing to observe (N12). An id
    /// never given is still refused.
    #[test]
    fn a_conversation_end_passes_over_sources_it_no_longer_has() {
        let (_scratch, mut store) = Scratch::new("end-unknown");
        for heard in ["one", "two", "three", "four"] {
            let line = json!({"op":"append","at_unix_ms":NOW,"heard":heard}).to_string();
            assert!(answer(&mut store, line.as_bytes(), NOW).wrote);
        }
        for id in [3, 4] {
            let line = json!({"op":"forget","id":id}).to_string();
            let forgot = answer(&mut store, line.as_bytes(), NOW).line;
            // A forget by id names the exchange it removed (#7771).
            assert_eq!(
                forgot,
                format!(
                    r#"{{"exchanges":{{"everyone":["{}"]}},"ok":true,"removed":1}}"#,
                    pai_msgs::history_turn_id(store.history_epoch(), "everyone", id)
                )
            );
        }
        let ended = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let prepared = ended(
            &mut store,
            json!({"op":"conversation_end","conversation":"talk","source_ids":[1,3,2]}),
        );
        assert_eq!(prepared["ok"], true, "{prepared}");
        assert_eq!(prepared["input"]["source_ids"], json!([1, 2]));
        // A conversation's end is no forget: it names no exchanges (#7771).
        assert!(prepared.get("exchanges").is_none(), "{prepared}");
        let submitted = ended(
            &mut store,
            json!({"op":"conversation_end","conversation":"later","source_ids":[4,2],"submit":true}),
        );
        assert_eq!(submitted["ok"], true, "{submitted}");
        let nothing = ended(
            &mut store,
            json!({"op":"conversation_end","conversation":"gone","source_ids":[3,4]}),
        );
        assert_eq!(nothing, json!({"ok":true,"reason":"forgotten"}));
        // An id this scope was never given is the caller's mistake, never a
        // forget.
        let never = ended(
            &mut store,
            json!({"op":"conversation_end","conversation":"never","source_ids":[1,999]}),
        );
        assert_eq!(never["error"], "bad_request", "{never}");
        // No sources at all is still the caller's mistake.
        let none = ended(
            &mut store,
            json!({"op":"conversation_end","conversation":"empty","source_ids":[]}),
        );
        assert_eq!(none["ok"], false, "{none}");
        // Another person's exchange is refused as before, never passed over
        // as if it were forgotten (the reviewer-lead's P3 on #2226). Each
        // person's records are numbered apart: their fifth is an id the
        // room's scope was never given.
        let mut theirs = Value::Null;
        for heard in ["a", "b", "c", "d", "e"] {
            let line =
                json!({"op":"append","person":"p-0123456789abcdef","at_unix_ms":NOW,"heard":heard});
            theirs =
                serde_json::from_str(&answer(&mut store, line.to_string().as_bytes(), NOW).line)
                    .unwrap();
        }
        assert_eq!(theirs["id"], 5, "{theirs}");
        let foreign = ended(
            &mut store,
            json!({"op":"conversation_end","conversation":"foreign","source_ids":[1, 5]}),
        );
        assert_eq!(foreign["ok"], false, "{foreign}");
    }

    /// The N12 follow-up (lamp-06c1, 28 Oct: `conversation_end ... refused
    /// error=bad_request` 2 ms after a `forget_everything`): ids are numbered
    /// per person, so the room's own ids, the same numbers, never make a
    /// person's forgotten exchange look known. Two scopes with overlapping
    /// ids: one of the person's three forgotten, the end observes the other
    /// two; everything of theirs forgotten, the end closes with nothing to
    /// observe; an id never given them is still refused.
    #[test]
    fn a_conversation_end_asks_only_the_persons_own_ids() {
        const MAI: &str = "p-0123456789abcdef";
        let (_scratch, mut store) = Scratch::new("end-per-person");
        let ask = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        // The room has ids 1..=8, more than the person will ever be given.
        for n in 0..8 {
            let line = ask(
                &mut store,
                json!({"op":"append","at_unix_ms":NOW,"heard":format!("room {n}")}),
            );
            assert_eq!(line["id"], n + 1, "{line}");
        }
        let mut ids = vec![];
        for heard in ["one", "two", "three"] {
            let line = ask(
                &mut store,
                json!({"op":"append","person":MAI,"at_unix_ms":NOW,"heard":heard}),
            );
            ids.push(line["id"].as_u64().unwrap());
        }
        assert_eq!(ids, [1, 2, 3], "the person's numbering is their own");
        let forgot = ask(&mut store, json!({"op":"forget","person":MAI,"id":ids[1]}));
        assert_eq!(forgot["ok"], true, "{forgot}");
        let prepared = ask(
            &mut store,
            json!({"op":"conversation_end","person":MAI,"conversation":"talk","source_ids":ids}),
        );
        assert_eq!(prepared["ok"], true, "{prepared}");
        assert_eq!(prepared["input"]["source_ids"], json!([ids[0], ids[2]]));

        let mut later = vec![];
        for heard in ["four", "five"] {
            let line = ask(
                &mut store,
                json!({"op":"append","person":MAI,"at_unix_ms":NOW,"heard":heard}),
            );
            later.push(line["id"].as_u64().unwrap());
        }
        let emptied = ask(&mut store, json!({"op":"forget_all","person":MAI}));
        assert_eq!(emptied["ok"], true, "{emptied}");
        for (conversation, submit, reply) in [
            ("later", false, json!({"ok":true,"reason":"forgotten"})),
            (
                "later2",
                true,
                json!({"ok":true,"submitted":false,"reason":"forgotten"}),
            ),
        ] {
            let closed = ask(
                &mut store,
                json!({"op":"conversation_end","person":MAI,"conversation":conversation,
                    "source_ids":later,"submit":submit}),
            );
            assert_eq!(closed, reply);
        }
        // Never given this person, though the room has an id 7: refused.
        let never = ask(
            &mut store,
            json!({"op":"conversation_end","person":MAI,"conversation":"never","source_ids":[7]}),
        );
        assert_eq!(never["error"], "bad_request", "{never}");
        // The room's own end is untouched by the person's wipe.
        let room = ask(
            &mut store,
            json!({"op":"conversation_end","conversation":"room","source_ids":[4, 5]}),
        );
        assert_eq!(room["input"]["source_ids"], json!([4, 5]), "{room}");
    }

    /// Friday's N12 on #3504: a forget, or a forget_everything, in an open
    /// conversation never gets its end refused. Three exchanges, one
    /// forgotten: the end is prepared on the other two. Then everything
    /// forgotten: the next end closes with nothing to observe, prepared or
    /// submitted, and keeps no job.
    #[test]
    fn a_conversation_end_after_a_forget_in_it_is_never_refused() {
        const MAI: &str = "p-0123456789abcdef";
        let (_scratch, mut store) = Scratch::new("end-after-forget");
        let ask = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let mut ids = vec![];
        for heard in ["one", "two", "three"] {
            let line = ask(
                &mut store,
                json!({"op":"append","person":MAI,"at_unix_ms":NOW,"heard":heard}),
            );
            ids.push(line["id"].as_u64().unwrap());
        }
        let forgot = ask(&mut store, json!({"op":"forget","person":MAI,"id":ids[1]}));
        assert_eq!(forgot["ok"], true, "{forgot}");
        let prepared = ask(
            &mut store,
            json!({"op":"conversation_end","person":MAI,"conversation":"talk","source_ids":ids}),
        );
        assert_eq!(prepared["ok"], true, "{prepared}");
        assert_eq!(prepared["input"]["source_ids"], json!([ids[0], ids[2]]));
        let heard: Vec<_> = prepared["input"]["records"]
            .as_array()
            .unwrap()
            .iter()
            .map(|record| record["heard"].clone())
            .collect();
        assert_eq!(heard, [json!("one"), json!("three")]);

        let mut later = vec![];
        for heard in ["four", "five"] {
            let line = ask(
                &mut store,
                json!({"op":"append","person":MAI,"at_unix_ms":NOW,"heard":heard}),
            );
            later.push(line["id"].as_u64().unwrap());
        }
        let emptied = ask(&mut store, json!({"op":"forget_all","person":MAI}));
        assert_eq!(emptied["ok"], true, "{emptied}");
        let closed = ask(
            &mut store,
            json!({"op":"conversation_end","person":MAI,"conversation":"later","source_ids":later}),
        );
        assert_eq!(closed, json!({"ok":true,"reason":"forgotten"}));
        let submitted = ask(
            &mut store,
            json!({"op":"conversation_end","person":MAI,"conversation":"later2",
                "source_ids":later,"submit":true}),
        );
        assert_eq!(
            submitted,
            json!({"ok":true,"submitted":false,"reason":"forgotten"})
        );
        // No job was kept: the same end again closes the same way.
        let again = ask(
            &mut store,
            json!({"op":"conversation_end","person":MAI,"conversation":"later","source_ids":later}),
        );
        assert_eq!(again, closed);
    }

    #[test]
    fn caller_refusals_and_overlong_lines_do_not_report_storage_or_write_evidence() {
        let (_scratch, mut store) = Scratch::new("refusal-metadata");
        for (request, code) in [
            ("not JSON".to_owned(), "bad_json"),
            (json!({"op":"missing"}).to_string(), "unknown_op"),
            (
                json!({"op":"remember","person":"../other","at_unix_ms":NOW,"text":"coffee"})
                    .to_string(),
                "bad_person",
            ),
            (
                json!({"op":"append","at_unix_ms":NOW,"heard":" "}).to_string(),
                "empty",
            ),
            (
                json!({"op":"remember","at_unix_ms":NOW,"text":" "}).to_string(),
                "empty",
            ),
            (
                json!({"op":"append_linked","at_unix_ms":NOW,"heard":"hello","source_ids":[999]})
                    .to_string(),
                "bad_request",
            ),
            (" ".repeat(protocol::MOST_LINE_BYTES + 1), "too_long"),
        ] {
            let answer = answer(&mut store, request.as_bytes(), NOW);
            assert!(!answer.storage_fault, "{code}");
            assert!(!answer.wrote, "{code}");
            let response: Value = serde_json::from_str(&answer.line).unwrap();
            assert_eq!(response["error"], code);
        }
    }

    #[test]
    fn a_sqlite_write_failure_reports_storage_but_no_write_evidence() {
        let (scratch, store) = Scratch::new("storage-metadata");
        drop(store);
        let database = rusqlite::Connection::open(scratch.0.join(DATABASE)).unwrap();
        database
            .execute_batch(
                "CREATE TRIGGER refuse_insert BEFORE INSERT ON entries BEGIN SELECT RAISE(ABORT,'private_abort_payload'); END;",
            )
            .unwrap();
        drop(database);
        let mut store = scratch.open();
        for request in [
            json!({"op":"append","at_unix_ms":NOW,"heard":"hello"}),
            json!({"op":"remember","at_unix_ms":NOW,"text":"coffee"}),
            json!({"op":"append_linked","at_unix_ms":NOW,"heard":"hello","source_ids":[]}),
        ] {
            let answer = answer(&mut store, request.to_string().as_bytes(), NOW);
            assert!(answer.storage_fault, "{}", answer.line);
            assert!(!answer.wrote);
            assert_eq!(
                answer.line,
                json!({"ok":false,"error":"storage","message":"the memory transaction could not be completed"})
                    .to_string()
            );
            assert_eq!(
                answer.log,
                format!(
                    "{} person=everyone refused error=storage",
                    request["op"].as_str().unwrap()
                )
            );
            assert!(!answer.log.contains("private_abort_payload"));
        }
        assert!(store.status(None).unwrap().is_empty());
    }

    #[test]
    fn every_opt_in_request_shape_in_the_document_parses() {
        let document = include_str!("../../../docs/memory.md");
        let (_, optional) = document
            .split_once("### Additional requests with `--memory-days`")
            .unwrap();
        let mut names = Vec::new();
        let mut submissions = Vec::new();
        for line in optional
            .lines()
            .map(str::trim)
            .filter(|s| s.starts_with("{\"op\""))
        {
            let request: Value = serde_json::from_str(line).unwrap();
            names.push(request["op"].as_str().unwrap().to_owned());
            if let Extra::ConversationEnd { submit, .. } =
                serde_json::from_value::<Extra>(request).unwrap()
            {
                submissions.push(submit);
            }
        }
        assert_eq!(
            names,
            [
                "search",
                "append_linked",
                // With the rules it may have followed (#813).
                "append_linked",
                "forget",
                "session_open",
                "session_close",
                "conversation_end",
                "conversation_end",
                "tidy_apply",
                // Who said the room's lines, forgotten (#2849).
                "forget_said"
            ]
        );
        assert_eq!(submissions, [false, true]);
    }

    /// #3113: `kept` with `observations` lists what the lamp noticed of a
    /// person beside what they asked it to keep, current ones only, so a
    /// forget by name finds "my favourite colour" kept on its own. Without
    /// it the listing is what it was, and no other person's is listed.
    #[test]
    fn kept_with_observations_lists_the_persons_current_observations_too() {
        const MAI: &str = "p-0123456789abcdef";
        const AN: &str = "p-fedcba9876543210";
        let (_scratch, mut store) = Scratch::new("kept-observations");
        let mai = Person::new(MAI).unwrap();
        let an = Person::new(AN).unwrap();
        let ask = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW + 9).line)
                .unwrap()
        };
        let wedding = ask(
            &mut store,
            json!({"op":"remember","person":MAI,"at_unix_ms":NOW,"text":"Sister's wedding is on Saturday."}),
        );
        assert_eq!(wedding, json!({"ok":true,"id":1}));
        let old = store.observe_for_test(&mai, NOW, "Favourite colour is blue.", false);
        let colour = store.observe_for_test(&mai, NOW + 1, "Favourite colour is violet.", true);
        store.observe_for_test(&an, NOW, "Favourite colour is green.", true);
        let texts = |line: &Value| -> Vec<(u64, String)> {
            line["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|entry| {
                    (
                        entry["id"].as_u64().unwrap(),
                        entry["text"].as_str().unwrap().to_owned(),
                    )
                })
                .collect()
        };
        let plain = ask(&mut store, json!({"op":"kept","person":MAI}));
        assert_eq!(
            texts(&plain),
            [(1, "Sister's wedding is on Saturday.".into())]
        );
        let off = ask(
            &mut store,
            json!({"op":"kept","person":MAI,"observations":false}),
        );
        assert_eq!(off, plain);
        let both = ask(
            &mut store,
            json!({"op":"kept","person":MAI,"observations":true,"max_bytes":16384}),
        );
        assert_eq!(
            texts(&both),
            [
                (1, "Sister's wedding is on Saturday.".into()),
                (colour, "Favourite colour is violet.".into())
            ],
            "{both}"
        );
        assert!(!texts(&both).iter().any(|(id, _)| *id == old));
        // Forgotten by its id, it is listed no more; the kept line stays.
        let forgotten = ask(&mut store, json!({"op":"forget","person":MAI,"id":colour}));
        assert_eq!(forgotten["removed"], 1, "{forgotten}");
        let after = ask(
            &mut store,
            json!({"op":"kept","person":MAI,"observations":true}),
        );
        assert_eq!(
            texts(&after),
            [(1, "Sister's wedding is on Saturday.".into())]
        );
        let theirs = ask(
            &mut store,
            json!({"op":"kept","person":AN,"observations":true}),
        );
        assert_eq!(texts(&theirs).len(), 1);
    }

    /// #9390 F2 (the voice's the stemmed recall): a search or recall
    /// with `stem` finds another form of a word ("kids", "kid"; "painting",
    /// "painted"), and, only when that finds nothing, a line sharing a
    /// word's first four characters ("photographs", "photos"). Without the
    /// field, the same requests find what they did.
    #[test]
    fn a_stemmed_search_finds_other_forms_then_falls_back_to_a_prefix() {
        let (_scratch, mut store) = Scratch::new("stem");
        let person = "p-0123456789abcdef";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let ids = |found: &Value| -> Vec<u64> {
            found["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|entry| entry["id"].as_u64().unwrap())
                .collect()
        };
        let line = |store: &mut Days, n: u64, heard: &str| {
            let added = send(
                store,
                json!({"op":"append","person":person,"at_unix_ms":NOW+n,"heard":heard,"said":"okay"}),
            );
            assert_eq!(added["ok"], true, "{added}");
            added["id"].as_u64().unwrap()
        };
        let kid = line(&mut store, 0, "The kid painted a small boat");
        let lake = line(&mut store, 1, "Photos of the lake trip");
        for op in ["search", "recall"] {
            let ask = |query: &str, stem: Option<bool>| {
                let mut request = json!({"op":op,"person":person,"query":query});
                if let Some(stem) = stem {
                    request["stem"] = json!(stem);
                }
                request
            };
            // Off: no other form is found, absent or false alike.
            for stem in [None, Some(false)] {
                let found = send(&mut store, ask("kids painting", stem));
                assert_eq!(found["ok"], true, "{found}");
                assert!(ids(&found).is_empty(), "{op}: {found}");
                assert!(ids(&send(&mut store, ask("photographs", stem))).is_empty());
                assert_eq!(ids(&send(&mut store, ask("kid", stem))), [kid]);
            }
            // On: the stem, then the prefix when the stem finds nothing.
            assert_eq!(
                ids(&send(&mut store, ask("kids painting", Some(true)))),
                [kid],
                "{op}"
            );
            assert_eq!(
                ids(&send(&mut store, ask("photographs", Some(true)))),
                [lake],
                "{op}"
            );
        }
        // The prefix is a fallback only: once the stem finds a line, a line
        // only the prefix would find is not given.
        let session = line(&mut store, 2, "A photograph session at noon");
        assert_eq!(
            ids(&send(
                &mut store,
                json!({"op":"search","person":person,"query":"photographs","stem":true})
            )),
            [session]
        );
    }

    /// #9390 lookup focus (`alias`): a role asked about ("brother") also
    /// asks for the name the person gave it ("my brother Soren"), so a line
    /// naming only "Soren" is found; without the field it is not. A search
    /// with it answers the names too (`aliases`).
    #[test]
    fn an_alias_search_finds_a_line_by_the_name_a_role_stands_for() {
        let (_scratch, mut store) = Scratch::new("alias");
        let person = "p-0123456789abcdef";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let mut ids = vec![];
        for (n, heard) in [
            "my brother Soren helps out on the farm",
            "Soren is thinking of proposing to Ilse",
        ]
        .into_iter()
        .enumerate()
        {
            let added = send(
                &mut store,
                json!({"op":"append","person":person,"at_unix_ms":NOW+n as u64,"heard":heard,"said":"okay"}),
            );
            ids.push(added["id"].as_u64().unwrap());
        }
        for op in ["search", "recall"] {
            let ask = |alias: bool| {
                let mut request = json!({"op":op,"person":person,"query":"big news brother shared","recall_v2":true});
                if alias {
                    request["alias"] = json!(true);
                }
                request
            };
            let found = |request: Value, store: &mut Days| -> Vec<u64> {
                let answer = send(store, request);
                assert_eq!(answer["ok"], true, "{answer}");
                answer["entries"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|e| e["id"].as_u64().unwrap())
                    .collect()
            };
            assert!(!found(ask(false), &mut store).contains(&ids[1]), "{op}");
            assert!(found(ask(true), &mut store).contains(&ids[1]), "{op}");
        }
        // A search with `alias` also answers the names it asked
        // (the role-name alias); without it, no such field.
        let search = |alias: bool| {
            let mut request =
                json!({"op":"search","person":person,"query":"big news brother shared"});
            if alias {
                request["alias"] = json!(true);
            }
            request
        };
        assert_eq!(send(&mut store, search(true))["aliases"], json!(["Soren"]));
        assert_eq!(send(&mut store, search(false)).get("aliases"), None);
    }

    /// `alias` (P3-8 on the told-batch): a search with it reads the names
    /// once, for the search and its `aliases` alike; one without it, or a
    /// recall without it, never reads them.
    #[test]
    fn the_alias_names_are_read_once_and_only_when_alias_is_asked() {
        let (_scratch, mut store) = Scratch::new("alias-reads");
        let person = "p-0123456789abcdef";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let added = send(
            &mut store,
            json!({"op":"append","person":person,"at_unix_ms":NOW,
                "heard":"my brother Soren helps out on the farm","said":"okay"}),
        );
        assert_eq!(added["ok"], true, "{added}");
        let reads = |store: &mut Days, request: Value| {
            crate::days::ALIAS_READS.with(|reads| reads.set(0));
            let answer = send(store, request);
            assert_eq!(answer["ok"], true, "{answer}");
            crate::days::ALIAS_READS.with(std::cell::Cell::get)
        };
        let ask = |op: &str, alias: bool| {
            let mut request = json!({"op":op,"person":person,"query":"news from my brother"});
            if alias {
                request["alias"] = json!(true);
            }
            request
        };
        assert_eq!(reads(&mut store, ask("search", true)), 1);
        assert_eq!(reads(&mut store, ask("search", false)), 0);
        assert_eq!(reads(&mut store, ask("recall", false)), 0);
    }

    /// `follow_ms` (the voice's the told next lines): a found
    /// exchange says the same person's next one said within the bound
    /// (`next`); not one said later, not another person's, and nothing
    /// without the field.
    #[test]
    fn a_search_with_follow_says_their_next_line_said_just_after() {
        let (_scratch, mut store) = Scratch::new("follow");
        let person = "p-0123456789abcdef";
        let other = "p-fedcba9876543210";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let add = |store: &mut Days, who: &str, at: u64, heard: &str| -> u64 {
            send(
                store,
                json!({"op":"append","person":who,"at_unix_ms":at,"heard":heard,"said":"okay"}),
            )["id"]
                .as_u64()
                .unwrap()
        };
        const MINUTE: u64 = 60_000;
        let start = NOW - 60 * MINUTE;
        add(&mut store, person, start, "my dog Biscuit is a beagle");
        add(&mut store, other, start + MINUTE, "the kettle is broken");
        let next = add(
            &mut store,
            person,
            start + 2 * MINUTE,
            "he's terrified of thunder",
        );
        add(
            &mut store,
            person,
            start + 20 * MINUTE,
            "Biscuit's lead is by the door",
        );
        add(
            &mut store,
            person,
            start + 40 * MINUTE,
            "the vet is on Friday",
        );
        let search = |follow: bool| {
            let mut request = json!({"op":"search","person":person,"query":"Biscuit"});
            if follow {
                request["follow_ms"] = json!(5 * MINUTE);
            }
            request
        };
        let found = send(&mut store, search(true));
        assert_eq!(found["ok"], true, "{found}");
        let entries = found["entries"].as_array().unwrap();
        let first = entries
            .iter()
            .find(|e| e["heard"] == "my dog Biscuit is a beagle")
            .unwrap();
        assert_eq!(first["next"]["id"], next, "{first}");
        assert_eq!(first["next"]["heard"], "he's terrified of thunder");
        // Its next line was said 20 minutes later: none.
        let lead = entries
            .iter()
            .find(|e| e["heard"] == "Biscuit's lead is by the door")
            .unwrap();
        assert_eq!(lead.get("next"), None, "{lead}");
        let plain = send(&mut store, search(false));
        assert!(
            plain["entries"]
                .as_array()
                .unwrap()
                .iter()
                .all(|e| e.get("next").is_none()),
            "{plain}"
        );
    }

    /// `follow_ms` and `changes` (#10404 pre-review P2-2): the lines they
    /// add count in `max_bytes`; one that does not fit is left out, and
    /// the room's search gets neither.
    #[test]
    fn linked_lines_count_in_max_bytes_and_never_the_rooms() {
        let (_scratch, mut store) = Scratch::new("follow-bytes");
        let person = "p-0123456789abcdef";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        const MINUTE: u64 = 60_000;
        let start = NOW - 60 * MINUTE;
        let long = format!("he only eats crickets {}", "x".repeat(200));
        for (who, at, heard) in [
            (Some(person), start, "my gecko Waffles is four".to_owned()),
            (Some(person), start + 2 * MINUTE, long.clone()),
            (
                None,
                start + 3 * MINUTE,
                "the gecko tank is warm".to_owned(),
            ),
            (None, start + 4 * MINUTE, "it needs a new lamp".to_owned()),
            (
                None,
                start + 9 * MINUTE,
                "scratch the gecko tank heater, it has a lamp instead".to_owned(),
            ),
        ] {
            let mut line = json!({"op":"append","at_unix_ms":at,"heard":heard,"said":"ok"});
            if let Some(who) = who {
                line["person"] = json!(who);
            }
            let added = send(&mut store, line);
            assert_eq!(added["ok"], true, "{added}");
        }
        let search = |who: Option<&str>, bytes: u64| {
            let mut line = json!({"op":"search","query":"gecko","max_bytes":bytes,
                "follow_ms":5 * MINUTE,"changes":true});
            if let Some(who) = who {
                line["person"] = json!(who);
            }
            line
        };
        let next = |answer: &Value| answer["entries"][0].get("next").cloned();
        // Room for the found line and its next one: told.
        let wide = send(&mut store, search(Some(person), 4096));
        assert_eq!(next(&wide).unwrap()["heard"], long.as_str(), "{wide}");
        // The found line's bytes and a little more: its next one is left out.
        let narrow = send(&mut store, search(Some(person), 100));
        assert_eq!(narrow["entries"].as_array().unwrap().len(), 1, "{narrow}");
        assert_eq!(next(&narrow), None, "{narrow}");
        // The room's: no next line, no change.
        let room = send(&mut store, search(None, 4096));
        assert_eq!(room["entries"].as_array().unwrap().len(), 2, "{room}");
        assert!(
            room["entries"]
                .as_array()
                .unwrap()
                .iter()
                .all(|e| e.get("next").is_none() && e.get("changed_by").is_none()),
            "{room}"
        );
    }

    /// `changes` (the voice's the told next lines): a found line says
    /// its later change, by the correction pull's rule, though the change
    /// shares no word asked; nothing without the field.
    #[test]
    fn a_search_with_changes_says_a_found_lines_later_change() {
        let (_scratch, mut store) = Scratch::new("changes");
        let person = "p-0123456789abcdef";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let mut ids = vec![];
        for (days, heard) in [
            (9, "I'm planning to cook her a mango curry for her birthday"),
            (
                3,
                "scratch the curry, I've booked us a pottery class instead",
            ),
        ] {
            let added = send(
                &mut store,
                json!({"op":"append","person":person,"at_unix_ms":NOW - days * 86_400_000,
                    "heard":heard,"said":"okay"}),
            );
            ids.push(added["id"].as_u64().unwrap());
        }
        let search = |changes: bool| {
            let mut request = json!({"op":"search","person":person,"query":"mango"});
            if changes {
                request["changes"] = json!(true);
            }
            request
        };
        let found = send(&mut store, search(true));
        let older = found["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == ids[0])
            .unwrap()
            .clone();
        assert_eq!(older["changed_by"]["id"], ids[1], "{found}");
        assert_eq!(
            older["changed_by"]["heard"],
            "scratch the curry, I've booked us a pottery class instead"
        );
        let plain = send(&mut store, search(false));
        assert!(
            plain["entries"]
                .as_array()
                .unwrap()
                .iter()
                .all(|e| e.get("changed_by").is_none()),
            "{plain}"
        );
        // A change past what `max_bytes` leaves after the found line is
        // left out (P3-5 on the told-batch).
        let mut narrow = search(true);
        narrow["max_bytes"] = json!(100);
        let narrow = send(&mut store, narrow);
        let entries = narrow["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 1, "{narrow}");
        assert_eq!(entries[0]["id"], ids[0], "{narrow}");
        assert_eq!(entries[0].get("changed_by"), None, "{narrow}");
    }

    /// `changes` and `follow_ms` (pre-review round 3 on the told-batch):
    /// each line they add takes its bytes from the room `max_bytes` leaves,
    /// so the next one fits only in what is left: a change first, then a
    /// next line; and of two found lines' next lines, only the first.
    #[test]
    fn each_linked_line_takes_its_bytes_from_the_room_left() {
        let (_scratch, mut store) = Scratch::new("link-room");
        let person = "p-0123456789abcdef";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        const MINUTE: u64 = 60_000;
        const DAY: u64 = 86_400_000;
        for (at, heard) in [
            (
                NOW - 9 * DAY,
                "I'm planning to cook her a mango curry for her birthday",
            ),
            (NOW - 9 * DAY + 2 * MINUTE, "she likes it very spicy"),
            (
                NOW - 3 * DAY,
                "scratch the curry, I've booked us a pottery class instead",
            ),
            (NOW - 2 * DAY, "my gecko Waffles is four"),
            (NOW - 2 * DAY + MINUTE, "he only eats crickets"),
            (NOW - DAY, "the gecko tank is warm"),
            (NOW - DAY + MINUTE, "it needs a new lamp"),
        ] {
            let added = send(
                &mut store,
                json!({"op":"append","person":person,"at_unix_ms":at,"heard":heard,"said":"ok"}),
            );
            assert_eq!(added["ok"], true, "{added}");
        }
        let bytes = |line: &Value| {
            ["heard", "said", "text"]
                .iter()
                .map(|field| line[field].as_str().map_or(0, str::len))
                .sum::<usize>()
        };
        let search = |query: &str, max_bytes: usize, changes: bool| {
            json!({"op":"search","person":person,"query":query,"max_bytes":max_bytes,
                "follow_ms":5 * MINUTE,"changes":changes})
        };
        // A change and a next line of one found line: room for both but
        // one byte, so the change is said and the next line is not.
        let wide = send(&mut store, search("mango", 4096, true));
        let entries = wide["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 1, "{wide}");
        let (found, change, next) = (&entries[0], &entries[0]["changed_by"], &entries[0]["next"]);
        assert_eq!(
            change["heard"],
            "scratch the curry, I've booked us a pottery class instead"
        );
        assert_eq!(next["heard"], "she likes it very spicy");
        let narrow = send(
            &mut store,
            search(
                "mango",
                bytes(found) + bytes(change) + bytes(next) - 1,
                true,
            ),
        );
        assert!(narrow["entries"][0].get("changed_by").is_some(), "{narrow}");
        assert_eq!(narrow["entries"][0].get("next"), None, "{narrow}");
        // Two found lines' next lines: room for both but one byte.
        let wide = send(&mut store, search("gecko", 4096, false));
        let entries = wide["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 2, "{wide}");
        assert!(entries.iter().all(|e| e.get("next").is_some()), "{wide}");
        let room = entries
            .iter()
            .map(|e| bytes(e) + bytes(&e["next"]))
            .sum::<usize>()
            - 1;
        let narrow = send(&mut store, search("gecko", room, false));
        let nexts = narrow["entries"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e.get("next").is_some())
            .count();
        assert_eq!(nexts, 1, "{narrow}");
    }

    /// `changes` and `follow_ms` (pre-review round 4 on the told-batch): a
    /// found kept record is no exchange, so it gets no `next` and no
    /// `changed_by` though an exchange of theirs follows it just after,
    /// and it spends none of the room left: a found exchange's next line
    /// that fits exactly is still said.
    #[test]
    fn a_found_kept_record_gets_no_linked_line_and_spends_no_room() {
        let (_scratch, mut store) = Scratch::new("kept-no-link");
        let person = "p-0123456789abcdef";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        const MINUTE: u64 = 60_000;
        let start = NOW - 60 * MINUTE;
        let kept = send(
            &mut store,
            json!({"op":"remember","person":person,"at_unix_ms":start,
                "text":"my gecko Waffles is four"}),
        );
        assert_eq!(kept["ok"], true, "{kept}");
        for (at, heard) in [
            (start + MINUTE, "he eats crickets"),
            (start + 10 * MINUTE, "the gecko tank is warm"),
            (start + 11 * MINUTE, "it needs a new lamp"),
        ] {
            let added = send(
                &mut store,
                json!({"op":"append","person":person,"at_unix_ms":at,"heard":heard,"said":"ok"}),
            );
            assert_eq!(added["ok"], true, "{added}");
        }
        let bytes = |line: &Value| {
            ["heard", "said", "text"]
                .iter()
                .map(|field| line[field].as_str().map_or(0, str::len))
                .sum::<usize>()
        };
        let search = |max_bytes: usize| {
            json!({"op":"search","person":person,"query":"gecko","max_bytes":max_bytes,
                "follow_ms":5 * MINUTE,"changes":true})
        };
        let wide = send(&mut store, search(4096));
        let entries = wide["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 2, "{wide}");
        let of = |entries: &[Value], kind: &str| {
            entries.iter().find(|e| e["kind"] == kind).cloned().unwrap()
        };
        let found = of(entries, "kept");
        assert_eq!(found["id"], kept["id"], "{wide}");
        assert_eq!(found.get("next"), None, "{wide}");
        assert_eq!(found.get("changed_by"), None, "{wide}");
        let exchange = of(entries, "exchange");
        assert_eq!(exchange["next"]["heard"], "it needs a new lamp", "{wide}");
        // Room for both found lines and the exchange's next line only.
        let room = bytes(&found) + bytes(&exchange) + bytes(&exchange["next"]);
        let narrow = send(&mut store, search(room));
        let entries = narrow["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 2, "{narrow}");
        assert_eq!(of(entries, "kept").get("next"), None, "{narrow}");
        assert_eq!(
            of(entries, "exchange")["next"]["heard"],
            "it needs a new lamp",
            "{narrow}"
        );
    }

    /// #9390 F2: `not_ids`, the conversation going on, are never found, so
    /// they take no place of an older line within the limit.
    #[test]
    fn the_conversation_going_on_takes_no_place_of_an_older_line() {
        let (_scratch, mut store) = Scratch::new("not-ids");
        let person = "p-0123456789abcdef";
        let send = |store: &mut Days, request: Value| -> Value {
            serde_json::from_str(&answer(store, request.to_string().as_bytes(), NOW).line).unwrap()
        };
        let mut added = vec![];
        for (n, heard) in [
            "The boat is blue",
            "Is the boat blue",
            "The boat? Blue, yes",
        ]
        .into_iter()
        .enumerate()
        {
            let line = send(
                &mut store,
                json!({"op":"append","person":person,"at_unix_ms":NOW+n as u64,"heard":heard,"said":"okay"}),
            );
            added.push(line["id"].as_u64().unwrap());
        }
        let (older, now) = (added[0], &added[1..]);
        for op in ["search", "recall"] {
            let found = send(
                &mut store,
                json!({"op":op,"person":person,"query":"boat","limit":1,"stem":true,"not_ids":now}),
            );
            assert_eq!(found["ok"], true, "{found}");
            let entries = found["entries"].as_array().unwrap();
            assert_eq!(entries.len(), 1, "{op}: {found}");
            assert_eq!(entries[0]["id"], older, "{op}: {found}");
            // And a day's recall with no words.
            let day = send(
                &mut store,
                json!({"op":"recall","person":person,"day":"2026-10-13","limit":8,"stem":true,"not_ids":now}),
            );
            assert!(
                day["entries"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|entry| entry["id"] == older),
                "{day}"
            );
        }
    }
}
