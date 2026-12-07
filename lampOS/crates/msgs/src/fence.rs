//! Which agent engines run a skill's script only inside the skill-start
//! fence (#7742): a network of its own per run, whose one way out is the
//! run's egress socket when the run is granted `net`. A web skill made for
//! such an engine may be written as its own code granted `net`; lamp-voice
//! gates that with its own switch, `LAMP_NET_CODE_EVERY_FENCE`
//! (`make_skill_local::net_code_by`).
//!
//! A fact of each engine's gateway, never a switch: OpenClaw's and
//! Hermes's both start a skill's run only through skill-start
//! (agent-gateway's `SKILL_START` and Hermes's fence policy). Codex and
//! Claude Code ("Codex", "Claude Code", the names lamp-voice gets) are
//! fenced only per run, behind lamp-tasks' `LAMP_TASKS_CODEX_FENCE` and
//! `LAMP_TASKS_CLAUDE_FENCE`, which this environment-free fact cannot see:
//! they stay false here until that fence is on in the product, and
//! lamp-tasks answers for a run itself (`direct::enforces_skill_fence`).

/// Whether `engine` (the lamp-tasks engine name, as "OpenClaw" or
/// "Hermes") runs a skill's script only inside the skill-start fence.
pub fn enforces_skill_fence(engine: &str) -> bool {
    matches!(engine, "OpenClaw" | "Hermes")
}

#[cfg(test)]
mod tests {
    use super::enforces_skill_fence;

    #[test]
    fn openclaw_and_hermes_run_a_skill_only_in_the_fence() {
        assert!(enforces_skill_fence("OpenClaw"));
        assert!(enforces_skill_fence("Hermes"));
    }

    #[test]
    fn any_other_engine_or_spelling_does_not() {
        for engine in ["Codex", "Claude Code", "", "openclaw", "hermes"] {
            assert!(!enforces_skill_fence(engine), "{engine}");
        }
    }
}
