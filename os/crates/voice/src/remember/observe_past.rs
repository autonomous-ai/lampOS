//! `lamp-voice probe-tools PROVIDER_CONFIG SECOND_CONFIG --observe --socket
//! PATH --person ID --day YYYY-MM-DD`: the voice's observation pass
//! (`LAMP_MEMORY_OBSERVE`) over a past day of a known person's exchanges,
//! against a lamp-memory already running, so the corpus kit can pass a
//! person's days as the live voice would have.
//!
//! The day's exchanges (`exchanges_after`, the person's scope, never the
//! room's) are cut into conversations by the writer's own rule: one ends
//! after [`CONVERSATION_IDLE`] without an exchange, or at [`SOURCE_IDS`].
//! Each is ended (`conversation_end`, `submit` false) and its frozen job run
//! through [`observe_job`], the voice's own pass, with the voice's model
//! ([`crate::second_provider::worker::memory_observer`]) and switches, its
//! clock set to the conversation's last exchange. What only the live voice
//! has is not given: the running note, the kept things a session was shown,
//! and the exchanges seen spoken by the person (a name of theirs is then
//! never kept, as for one not seen).
//!
//! It prints counts only, one `observe ` line a conversation: never a word.
use super::{
    CONVERSATION_IDLE, OBSERVE_FORGETS, SOURCE_IDS, WRITER_DEADLINE, bounded_exchange_up_to,
    conversation_end, day_name, events_on, for_person, local_day, needs_face, observe_job,
    observe_on, replaces_on,
};
use lamp_local_time::LocalTime;
use serde_json::{Value, json};
use std::{
    io,
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};

/// The most exchanges one read asks for, and the most its answer is read
/// to, as the history sender reads them (`history_send`).
const PAGE: u64 = 20;
const PAGE_BYTES: usize = 131_072;

/// `--observe --socket PATH --person ID --day YYYY-MM-DD`.
#[derive(Debug, PartialEq, Eq)]
pub struct Asked {
    /// The running lamp-memory's socket, absolute.
    pub socket: PathBuf,
    /// A known person's id: the room is never observed.
    pub person: String,
    /// The local day, in days since 1970-01-01.
    pub day: i64,
}

/// What `probe-tools`' words after its two files ask of this probe: `None`
/// when they do not begin with `--observe`, `Some(None)` for options it
/// does not take.
pub fn asked(rest: &[String]) -> Option<Option<Asked>> {
    match rest {
        [first, options @ ..] if first == "--observe" => Some(Asked::parse(options)),
        _ => None,
    }
}

impl Asked {
    fn parse(options: &[String]) -> Option<Self> {
        let (mut socket, mut person, mut day) = (None, None, None);
        let mut options = options.iter();
        while let Some(option) = options.next() {
            match option.as_str() {
                "--socket" => socket = Some(PathBuf::from(options.next()?)),
                "--person" => person = Some(options.next()?.clone()),
                "--day" => day = Some(crate::local_time::day_of(options.next()?)?),
                _ => return None,
            }
        }
        Some(Self {
            socket: socket.filter(|socket: &PathBuf| socket.is_absolute())?,
            person: person.filter(|person: &String| lamp_msgs::known::is_person_id(person))?,
            day: day?,
        })
    }
}

/// `exchanges`, `(id, at_unix_ms)` oldest first, cut into conversations as
/// the writer cuts them: a new one after [`CONVERSATION_IDLE`] without an
/// exchange, or once one has [`SOURCE_IDS`].
pub(crate) fn conversations(exchanges: &[(u64, u64)]) -> Vec<Vec<(u64, u64)>> {
    let idle = CONVERSATION_IDLE.as_millis() as u64;
    let mut all: Vec<Vec<(u64, u64)>> = Vec::new();
    for &(id, at) in exchanges {
        match all.last_mut() {
            Some(last)
                if last.len() < SOURCE_IDS
                    && last
                        .last()
                        .is_some_and(|&(_, before)| at.saturating_sub(before) < idle) =>
            {
                last.push((id, at))
            }
            _ => all.push(vec![(id, at)]),
        }
    }
    all
}

/// `person`'s exchanges on local `day`, `(id, at_unix_ms)` oldest first.
/// Ids and times only are kept.
fn day_exchanges(
    socket: &Path,
    person: &str,
    day: i64,
    zone: Option<&LocalTime>,
) -> io::Result<Vec<(u64, u64)>> {
    let mut found = Vec::new();
    let mut after = 0;
    loop {
        let line = json!({"op":"exchanges_after","after":after,"limit":PAGE});
        let page = bounded_exchange_up_to(
            socket,
            &for_person(line, Some(person)),
            WRITER_DEADLINE,
            PAGE_BYTES,
        )
        .filter(|page| page["ok"] == true)
        .ok_or_else(|| io::Error::other("the memory did not give the person's exchanges"))?;
        let mut last = after;
        for exchange in page["exchanges"].as_array().into_iter().flatten() {
            let (Some(id), Some(at)) = (exchange["id"].as_u64(), exchange["at_unix_ms"].as_u64())
            else {
                continue;
            };
            last = last.max(id);
            if local_day(at, zone) == day {
                found.push((id, at));
            }
        }
        if last == after || page["more"] != true {
            break;
        }
        after = last;
    }
    found.sort_by_key(|&(id, at)| (at, id));
    Ok(found)
}

/// The voice's observation pass over `person`'s `day` on the lamp-memory at
/// `socket`, its model `observer`: one line of counts a conversation.
pub(crate) fn day(
    socket: &Path,
    person: &str,
    day: i64,
    zone: Option<&LocalTime>,
    observer: &dyn Fn(&Value) -> Option<Value>,
) -> io::Result<Vec<String>> {
    let switches = (events_on(), needs_face::on(), replaces_on());
    let name = day_name(day);
    let mut lines = Vec::new();
    for (n, conversation) in conversations(&day_exchanges(socket, person, day, zone)?)
        .iter()
        .enumerate()
    {
        let ids: Vec<u64> = conversation.iter().map(|&(id, _)| id).collect();
        let ended = conversation.last().map_or(0, |&(_, at)| at);
        let line = |what: String| {
            format!(
                "observe day={name} conv={} lines={} {what}",
                n + 1,
                ids.len()
            )
        };
        let input = conversation_end(
            socket,
            &format!("probe-observe-{name}-c{:x}", n + 1),
            &ids,
            Some(person),
            false,
        )
        .filter(|answer| answer["ok"] == true && answer["reason"] != "forgotten")
        .and_then(|answer| answer.get("input").cloned())
        .filter(|input| input["job"].is_string());
        let Some(input) = input else {
            lines.push(line("made=0 kept=0 job=none".to_owned()));
            continue;
        };
        let job = (
            Some(person.to_owned()),
            input,
            OBSERVE_FORGETS.load(Ordering::Acquire),
            Vec::new(),
            Vec::new(),
            false,
        );
        let (made, kept) = observe_job(socket, observer, job, switches, (ended, zone));
        lines.push(line(format!("made={made} kept={kept}")));
    }
    Ok(lines)
}

/// [`day`] with the voice's own model for the pass, on the lamp's zone, as
/// the second route asks it; nothing with `LAMP_MEMORY_OBSERVE` off.
pub fn run(second_config: &Path, asked: &Asked) -> io::Result<()> {
    if !observe_on() {
        println!("observe off: LAMP_MEMORY_OBSERVE and LAMP_MEMORY_DAYS are not both on");
        return Ok(());
    }
    let config = crate::second_config::load_from_path(second_config)?
        .with_environment(|name| std::env::var_os(name))?;
    let credentials = std::env::var_os(crate::second_config::CREDENTIALS_ENV);
    let observer =
        crate::second_provider::worker::memory_observer(&config, credentials.as_deref())?;
    let zone = crate::local_time::system();
    for line in day(&asked.socket, &asked.person, asked.day, zone, &*observer)? {
        println!("{line}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    const PERSON: &str = "p-0000000000005e57";
    /// 2026-11-25 00:00 UTC.
    const MIDNIGHT: u64 = 1_795_564_800_000;

    fn words(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn the_words_are_parsed_and_bad_ones_refused() {
        assert_eq!(asked(&words(&["--nightly"])), None);
        assert_eq!(asked(&words(&[])), None);
        let day = ["--day", "2026-11-25"];
        let good = |socket: &str, person: &str| {
            let mut all = vec!["--observe", "--socket", socket, "--person", person];
            all.extend(day);
            asked(&words(&all)).unwrap()
        };
        assert_eq!(
            good("/run/m.sock", PERSON),
            Some(Asked {
                socket: PathBuf::from("/run/m.sock"),
                person: PERSON.to_owned(),
                day: crate::local_time::day_of("2026-11-25").unwrap(),
            })
        );
        assert_eq!(good("m.sock", PERSON), None);
        assert_eq!(good("/run/m.sock", "room"), None);
        assert_eq!(
            asked(&words(&["--observe", "--socket", "/m", "--person", PERSON])),
            Some(None)
        );
    }

    /// The writer's rule: a gap of [`CONVERSATION_IDLE`] or more begins a
    /// new conversation, less goes on; [`SOURCE_IDS`] closes one.
    #[test]
    fn conversations_are_cut_by_the_idle_rule_and_the_source_bound() {
        let idle = CONVERSATION_IDLE.as_millis() as u64;
        let at = [0, 1_000, 1_000 + idle - 1, 1_000 + 2 * idle - 1];
        let exchanges: Vec<(u64, u64)> = (1..).zip(at).collect();
        let cut = conversations(&exchanges);
        assert_eq!(cut, [&exchanges[..3], &exchanges[3..]]);
        let long: Vec<(u64, u64)> = (1..=SOURCE_IDS as u64 + 1).map(|id| (id, id)).collect();
        let cut = conversations(&long);
        assert_eq!(
            cut.iter().map(Vec::len).collect::<Vec<_>>(),
            [SOURCE_IDS, 1]
        );
    }

    /// A lamp-memory on a socket of the test's own: the day's exchanges in
    /// two pages, a job for each end, and every line it was sent.
    fn fake_memory(socket: &Path, exchanges: Vec<(u64, u64)>) -> Arc<Mutex<Vec<Value>>> {
        use std::io::{BufRead, Write};
        let _ = std::fs::remove_file(socket);
        let listener = std::os::unix::net::UnixListener::bind(socket).unwrap();
        let sent = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&sent);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut line = String::new();
                std::io::BufReader::new(&stream)
                    .read_line(&mut line)
                    .unwrap();
                let line: Value = serde_json::from_str(&line).unwrap();
                let answer = match line["op"].as_str() {
                    Some("exchanges_after") => {
                        let after = line["after"].as_u64().unwrap();
                        let page: Vec<Value> = exchanges
                            .iter()
                            .filter(|(id, _)| *id > after)
                            .take(3)
                            .map(|(id, at)| json!({"id":id,"at_unix_ms":at,"heard":"I like tea.","said":"Noted."}))
                            .collect();
                        let more = exchanges.iter().filter(|(id, _)| *id > after).count() > 3;
                        json!({"ok":true,"exchanges":page,"more":more})
                    }
                    Some("conversation_end") => {
                        let records: Vec<Value> = line["source_ids"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|id| json!({"id":id,"at_unix_ms":0,"kind":"exchange","heard":"I like tea.","said":"Noted.","text":""}))
                            .collect();
                        json!({"ok":true,"input":{"job":line["conversation"],"records":records,
                            "source_ids":line["source_ids"],"previous":[]}})
                    }
                    Some("tidy_apply") => {
                        let n = line["observations"].as_array().map_or(0, Vec::len);
                        json!({"ok":true,"ids":(1..=n).collect::<Vec<_>>()})
                    }
                    _ => json!({"ok":false}),
                };
                kept.lock().unwrap().push(line);
                stream.write_all(format!("{answer}\n").as_bytes()).unwrap();
            }
        });
        sent
    }

    /// The probe reads the person's day, cuts it by the idle rule, ends each
    /// conversation unsubmitted and runs its job through [`observe_job`]
    /// with the stub model: one `tidy_apply` a conversation, all in the
    /// person's scope, and its lines counts only.
    #[test]
    fn a_day_is_observed_a_conversation_at_a_time_through_the_shared_pass() {
        let socket = std::env::temp_dir().join(format!("observe-past-{}.sock", std::process::id()));
        let idle = CONVERSATION_IDLE.as_millis() as u64;
        let noon = MIDNIGHT + 12 * 3_600_000;
        // Two the day before, three in one talk, then two after a pause:
        // the day after's one is left out.
        let at = [
            MIDNIGHT - 2,
            MIDNIGHT - 1,
            noon,
            noon + 10_000,
            noon + 20_000,
            noon + 20_000 + idle,
            noon + 30_000 + idle,
            MIDNIGHT + 86_400_000,
        ];
        let sent = fake_memory(&socket, (1..).zip(at).collect());
        let asked_model = Arc::new(Mutex::new(0));
        let counted = Arc::clone(&asked_model);
        let model = move |input: &Value| {
            assert!(input["job"].is_string());
            *counted.lock().unwrap() += 1;
            Some(
                json!({"observations":[{"text":"Likes tea.","category":"preference","source_ids":[input["source_ids"][0]],"supersedes":null}]}),
            )
        };
        let day = crate::local_time::day_of("2026-11-25").unwrap();
        let utc = LocalTime::Offset(0);
        let lines = super::day(&socket, PERSON, day, Some(&utc), &model).unwrap();
        let _ = std::fs::remove_file(&socket);
        assert_eq!(
            lines,
            [
                "observe day=2026-11-25 conv=1 lines=3 made=1 kept=1",
                "observe day=2026-11-25 conv=2 lines=2 made=1 kept=1",
            ]
        );
        assert!(lines.iter().all(|line| !line.contains("tea")));
        assert_eq!(*asked_model.lock().unwrap(), 2);
        let sent = sent.lock().unwrap();
        assert!(sent.iter().all(|line| line["person"] == PERSON));
        let ends: Vec<(&Value, &Value)> = sent
            .iter()
            .filter(|line| line["op"] == "conversation_end")
            .map(|line| (&line["source_ids"], &line["submit"]))
            .collect();
        assert_eq!(
            ends,
            [
                (&json!([3, 4, 5]), &json!(false)),
                (&json!([6, 7]), &json!(false))
            ]
        );
        assert_eq!(
            sent.iter()
                .filter(|line| line["op"] == "tidy_apply")
                .count(),
            2
        );
    }
}
