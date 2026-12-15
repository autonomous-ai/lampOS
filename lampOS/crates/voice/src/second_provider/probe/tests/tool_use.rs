//! First chat decisions on synthetic spoken transcripts. No tool is dispatched.
//! Only built in the virtual lamp. The scorer runs offline on the private file.
use super::super::{
    net::{self, Chat, ChatEvent, Message, ToolCall},
    worker,
};
use serde_json::json;
use std::{
    fs::OpenOptions,
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    sync::Arc,
    time::Duration,
};

const CASES: &str = include_str!("tool_use.tsv");
const FIRST: usize = 200;
const FOLLOW: usize = 40;

#[derive(Default)]
struct Turn {
    text: String,
    calls: Vec<ToolCall>,
    before_call: Option<usize>,
}

async fn ask(chat: &Chat, messages: &[Message]) -> net::Result<Turn> {
    let mut stream = chat.send(messages).await?;
    let mut turn = Turn::default();
    while let Some(event) = stream.next().await? {
        match event {
            ChatEvent::Text(words) => turn.text.push_str(&words),
            ChatEvent::Calling(_) | ChatEvent::Argued(_, _) => {
                turn.before_call.get_or_insert(turn.text.len());
            }
            ChatEvent::ToolCalls(calls) => {
                turn.before_call.get_or_insert(turn.text.len());
                turn.calls.extend(calls);
            }
            _ => {}
        }
    }
    Ok(turn)
}

const HISTORY: &str = include_str!("tool_history.tsv");
const HISTORY_COUNT: usize = 40;

struct Case {
    group: &'static str,
    expected: &'static str,
    said: &'static str,
    prior: Option<(&'static str, &'static str, &'static str)>,
}

impl Case {
    fn append(&self, messages: &mut Vec<Message>) {
        let mut first = None;
        if let Some((person, lamp, tool)) = self.prior {
            let mut calls = Vec::new();
            if self.group == "second_action" {
                first = Some(tool);
            } else if tool != "-" {
                calls.push(crate::thread::KeptCall {
                    id: "kept-1-0".into(),
                    name: tool.into(),
                    args: json!({}),
                    result: None,
                });
            }
            messages.extend(worker::messages_told(crate::thread::Recent {
                person: person.into(),
                lamp: lamp.into(),
                written: None,
                room: false,
                cut: false,
                calls,
            }));
        }
        messages.push(Message::user(self.said));
        // Begin the measured round after the first action of this same request.
        if let Some(name) = first {
            let call = ToolCall {
                id: "first".into(),
                name: name.into(),
                args: json!({}),
                extra: None,
            };
            messages.push(Message::assistant_calls(None, &[call]));
            messages.push(Message::tool(
                "first",
                json!({"ok":true,"done":true}).to_string(),
            ));
        }
    }
}

fn cases(history: bool) -> io::Result<Vec<Case>> {
    let (data, count) = if history {
        (HISTORY, HISTORY_COUNT)
    } else {
        (CASES, FIRST)
    };
    let mut rows = Vec::new();
    for row in data.lines() {
        let fields: Vec<_> = row.split('\t').collect();
        let (group, expected, said, prior) = match fields.as_slice() {
            &[g, e, s] if !history => (g, e, s, None),
            &[g, e, s, user, reply, tool] if history => (g, e, s, Some((user, reply, tool))),
            _ => return Err(io::Error::other("bad tool-use row")),
        };
        rows.push(Case {
            group,
            expected,
            said,
            prior,
        });
    }
    if rows.len() != count {
        return Err(io::Error::other("unexpected tool-use case count"));
    }
    Ok(rows)
}

/// Use the running virtual lamp's existing provider paths and tool catalogs.
/// A new file is required even after an interrupted run. There is no resume.
pub async fn run(provider: &Path, second: &Path, output: &Path, history: bool) -> io::Result<()> {
    let rows = cases(history)?;
    let limit = if history {
        HISTORY_COUNT
    } else {
        FIRST + FOLLOW
    };
    let flags = crate::tools::arguments_from_environment();
    let (settings, rest) = crate::tools::take(&flags)?;
    if !rest.is_empty()
        || settings.memory.is_none()
        || settings.tasks.is_none()
        || !settings.use_skill
    {
        return Err(io::Error::other(
            "need the virtual lamp's memory, tasks and skills settings",
        ));
    }
    let tools = worker::chat_tools(&settings, &[], true);
    for name in rows.iter().flat_map(|row| {
        std::iter::once(row.expected)
            .chain(row.prior.map(|(_, _, tool)| tool).filter(|t| *t != "-"))
    }) {
        if name != "none" && !tools.iter().any(|tool| tool.name == name) {
            return Err(io::Error::other(format!(
                "missing declaration {name}, no requests sent"
            )));
        }
    }
    let skills = crate::tools::skill_tools(&settings);
    let skill_note = crate::use_skill::section_told(
        &skills,
        &crate::tools::core_skills(&settings),
        &crate::tools::skill_whens(&settings),
    );
    let character = crate::config::ProviderConfig::load(provider)?.instruction(false)?;
    let spoken = worker::spoken_character(&character, true, true);
    let context = format!("{spoken}\n\n{skill_note}");
    let config = crate::second_config::load_from_path(second)?
        .with_environment(|name| std::env::var_os(name))?;
    let credentials = std::env::var_os(crate::second_config::CREDENTIALS_ENV);
    let (base, key) = super::tools::deepseek_route(&config, credentials.as_deref())?;
    let model = &config.hosted.deepseek_model;
    let declare: net::Declare = Arc::new(move || tools.clone());
    // Plain requests avoid the relay's gzip refusal retry.
    let chat = Chat::deepseek_at(&base, model, key.expose(), declare, false)
        .map_err(|_| io::Error::other("chat setup failed"))?
        .replying();
    let mut log = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(output)?;
    writeln!(
        log,
        "{}",
        json!({"model":model,"cases":rows.len(),"max_calls":limit})
    )?;
    let mut calls = 0;
    let mut failures = 0;
    let mut follow = 0;
    for (index, row) in rows.into_iter().enumerate() {
        let (group, expected) = (row.group, row.expected);
        let id = index + 1;
        let clock = "\n\nIt is Monday 16 November 2026 at 08:00 in Ho Chi Minh City. One person is at the desk.";
        let mut messages = worker::system_message(&context, Some(clock), "", None, None).messages();
        messages.push(Message::system(worker::call_note(true)));
        row.append(&mut messages);
        for phase in ["choice", "failed_tool"] {
            if calls >= limit {
                return Err(io::Error::other("budget exhausted"));
            }
            calls += 1;
            writeln!(log, "{}", json!({"attempt":calls,"id":id,"phase":phase}))?;
            log.flush()?;
            let result = tokio::time::timeout(Duration::from_secs(30), ask(&chat, &messages)).await;
            let Ok(Ok(turn)) = result else {
                writeln!(log, "{}", json!({"id":id,"phase":phase,"error":true}))?;
                failures += 1;
                if failures == 3 {
                    return Err(io::Error::other(
                        "three consecutive request failures, stopped",
                    ));
                }
                break;
            };
            failures = 0;
            let names: Vec<_> = turn.calls.iter().map(|c| &c.name).collect();
            writeln!(
                log,
                "{}",
                json!({"id":id,"phase":phase,"group":group,"expected":expected,"tools":names,"text":turn.text,"before_call_bytes":turn.before_call})
            )?;
            // Preselect one in four tool requests across every category.
            if history
                || phase != "choice"
                || expected == "none"
                || index % 4 != 0
                || turn.calls.is_empty()
                || follow >= FOLLOW
            {
                break;
            }
            follow += 1;
            messages.push(Message::assistant_calls(
                (!turn.text.is_empty()).then_some(turn.text),
                &turn.calls,
            ));
            for call in turn.calls {
                messages.push(Message::tool(
                    call.id,
                    r#"{"ok":false,"error":"unavailable","done":false}"#,
                ));
            }
        }
    }
    eprintln!("tool-use: {calls} chat sends, {follow} after a simulated failure");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_mix_and_budget() {
        let rows = cases(false).unwrap();
        let mut lines = std::collections::BTreeSet::new();
        assert!(
            rows.iter()
                .all(|row| !row.said.is_empty() && lines.insert(row.said))
        );
        assert_eq!(rows.iter().filter(|row| row.expected == "none").count(), 40);
        assert_eq!(
            rows.iter()
                .step_by(4)
                .filter(|row| row.expected != "none")
                .count(),
            FOLLOW
        );
        assert_eq!(FIRST + FOLLOW, 240);
    }

    #[test]
    fn history_rounds_have_one_pending_action() {
        let rows = cases(true).unwrap();
        for group in ["follow_up", "correction", "second_action", "after_refusal"] {
            assert_eq!(rows.iter().filter(|r| r.group == group).count(), 10);
        }
        for row in rows {
            let mut messages = Vec::new();
            row.append(&mut messages);
            let roles: Vec<_> = messages.iter().map(|m| m.role).collect();
            let expected: &[&str] = match row.group {
                "second_action" => &["user", "assistant", "user", "assistant", "tool"],
                "after_refusal" => &["user", "assistant", "user"],
                _ => &["user", "assistant", "tool", "assistant", "user"],
            };
            assert_eq!(roles, expected);
            assert_ne!(row.expected, "none");
        }
    }
}
