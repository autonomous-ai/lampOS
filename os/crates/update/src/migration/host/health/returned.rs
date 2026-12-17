//! Read-only evidence after replay. Legacy publishers stamp elapsed process
//! time, so comparing their timestamps with the system boot clock is invalid.
use super::*;

#[derive(Default)]
pub struct ReturnCheck {
    first: Option<(String, u64)>,
}

impl ReturnCheck {
    fn advanced(&mut self, publisher: &str, seq: u64) -> Result<(), String> {
        if publisher.is_empty() || seq == 0 {
            return Err("invalid legacy health identity".into());
        }
        let (prior, start) = self
            .first
            .get_or_insert_with(|| (publisher.to_owned(), seq));
        if prior == publisher && seq <= *start {
            return Err("waiting for renewed legacy health".into());
        }
        Ok(())
    }

    pub fn verify(
        &mut self,
        before: &Before,
        originals: &super::super::Units,
    ) -> Result<(), String> {
        let message = report(None)?;
        self.advanced(&message.header.boot, message.header.seq)?;
        before.compare(&diagnostics(
            &message.parse().map_err(|_| "invalid legacy health")?,
        )?)?;
        let mut names = vec!["show", "--all", PROPERTIES];
        names.extend(
            before
                .live
                .iter()
                .chain(&before.completed)
                .map(String::as_str),
        );
        // Previously completed jobs are queued without waiting. Do not accept
        // a previous success while their new start is still waiting on a unit.
        let jobs = query(&["list-jobs", "--no-legend"])?;
        let shown = query(&names)?;
        restored(before, originals, &jobs, &shown)
    }
}

fn restored(
    before: &Before,
    originals: &super::super::Units,
    jobs: &str,
    shown: &str,
) -> Result<(), String> {
    let mut left: BTreeSet<_> = before
        .live
        .union(&before.completed)
        .map(String::as_str)
        .collect();
    if !before.live.contains("lamp-health.service") {
        return Err("missing legacy health service baseline".into());
    }
    for line in jobs.lines().filter(|s| !s.trim().is_empty()) {
        let name = line.split_whitespace().nth(1).ok_or("invalid legacy job")?;
        if left.contains(name) {
            return Err(format!("legacy start pending: {name}"));
        }
    }
    for row in shown.trim().split("\n\n") {
        let name = field(row, "Id").ok_or("missing restored unit identity")?;
        if !left.remove(name)
            || field(row, "LoadState") != Some("loaded")
            || field(row, "NeedDaemonReload") != Some("no")
        {
            return Err("unexpected or stale restored unit".into());
        }
        let text = originals.get(name).ok_or("missing restored unit")?;
        // A completed one-shot may have consumed its own condition (for
        // example, Wi-Fi restore). A failed start or held worker is not a skip.
        if before.completed.contains(name)
            && clean_skip(row, false)
            && field(row, "StatusText").is_some_and(|s| !s.starts_with(judge::HELD))
            && text.lines().any(|line| {
                if field(row, "ConditionResult") == Some("no") {
                    line.starts_with("Condition") && line.contains('=')
                } else {
                    line.starts_with("ExecCondition=")
                }
            })
        {
            continue;
        }
        // Reuse the same readiness and clean-exit rules as forward capture.
        let normalized = row.replacen(&format!("Id={name}"), &format!("Id={}", candidate(name)), 1);
        decision(&normalized, text).map_err(|why| format!("{name}: {why}"))?;
    }
    if !left.is_empty() {
        return Err("incomplete restored unit evidence".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEALTH: &str = "lamp-health.service";
    const BODY: &str = "lamp-body.service";
    const WIFI: &str = "lamp-setup-wifi-restore.service";
    const RUN: &str = "LoadState=loaded\nNeedDaemonReload=no\nActiveState=active\nSubState=running\nMainPID=32\nConditionResult=yes\nResult=success\nNRestarts=0\nStatusText=";
    const DONE: &str = "LoadState=loaded\nNeedDaemonReload=no\nActiveState=inactive\nSubState=dead\nMainPID=0\nConditionResult=yes\nResult=success\nNRestarts=0\nExecMainStatus=0\nExecMainStartTimestampMonotonic=1\nStatusText=";

    fn check(body: &str, wifi: &str, jobs: &str) -> Result<(), String> {
        let before = Before {
            live: [HEALTH.into(), BODY.into()].into(),
            completed: [WIFI.into()].into(),
            parts: BTreeSet::new(),
        };
        let units = BTreeMap::from([
            (HEALTH.into(), String::new()),
            (BODY.into(), String::new()),
            (
                WIFI.into(),
                "ConditionPathExists=/required\nType=oneshot".into(),
            ),
        ]);
        let rows = format!("Id={HEALTH}\n{RUN}\n\nId={BODY}\n{body}\n\nId={WIFI}\n{wifi}");
        restored(&before, &units, jobs, &rows)
    }

    #[test]
    fn active_but_held_body_blocks_reversal_until_ready() {
        let held = format!("{RUN}{}test", judge::HELD);
        assert!(check(&held, DONE, "").is_err());
        assert!(check(&RUN.replace("MainPID=32", "MainPID=0"), DONE, "").is_err());
        assert!(check(RUN, DONE, "").is_ok());
    }

    #[test]
    fn queued_or_failed_one_shot_is_not_a_consumed_condition() {
        assert!(check(RUN, DONE, &format!("85 {WIFI} start waiting")).is_err());
        let failed = DONE
            .replace("inactive", "failed")
            .replace("success", "exit-code");
        assert!(check(RUN, &failed, "").is_err());
        let skip = DONE.replace("ConditionResult=yes", "ConditionResult=no");
        assert!(check(RUN, &skip, "").is_ok());
        assert!(check(RUN, &skip.replace("success", "exec-condition"), "").is_err());
        assert!(check(RUN, &skip.replace("success", "exit-code"), "").is_err());
        assert!(check(RUN, DONE, "16 unrelated.service start waiting").is_ok());
    }

    #[test]
    fn missing_or_expired_retained_health_cannot_prove_return() {
        assert!(checked_report(None, None).is_err());
        let mut message = pai_bus::Message {
            header: pai_bus::Header {
                topic: "lamp/health".into(),
                kind: pai_bus::Kind::Latest,
                enc: pai_bus::JSON.into(),
                type_name: Some(Health::TYPE.into()),
                source: "health".into(),
                boot: "f".repeat(16),
                seq: 1,
                at_us: 1,
                at_unix_ms: 1,
                expires_ms: Health::declaration().lifespan_ms,
                clock: None,
            },
            payload: vec![],
            gap: 0,
            publisher_restarted: false,
            expired: true,
        };
        assert!(checked_report(Some(message.clone()), None).is_err());
        message.expired = false;
        assert!(checked_report(Some(message.clone()), None).is_ok());
        assert!(checked_report(Some(message), Some(2)).is_err());
    }

    #[test]
    fn legacy_publishers_must_change_or_advance_after_replay() {
        let mut check = ReturnCheck::default();
        assert!(check.advanced("", 1).is_err());
        assert!(check.advanced("old", 9).is_err());
        assert!(check.advanced("old", 9).is_err());
        assert!(check.advanced("old", 8).is_err());
        assert!(check.advanced("old", 10).is_ok());
        assert!(check.advanced("new", 1).is_ok());
    }
}
