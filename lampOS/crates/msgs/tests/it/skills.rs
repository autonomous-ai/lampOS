//! `skills/events`: what a physical skill did and why.
use lamp_bus::Kind;
use lamp_msgs::{
    CatalogSkill, SkillCatalog, SkillEvent, SkillHolds, SkillStage, SkillTask, SkillTaskStage,
    SkillTools, declaration_of, skills_topics,
};
use serde_json::{Value, json};

fn answered() -> SkillEvent {
    SkillEvent {
        skill: "welcome-back".into(),
        stage: SkillStage::Answered,
        why: "policy hello: the ask is skipped".into(),
        allowed: Some(true),
    }
}

#[test]
fn an_event_is_written_as_intended_and_ignores_fields_added_later() {
    let event = answered();
    event.check().unwrap();
    let text = serde_json::to_string(&event).unwrap();
    assert_eq!(
        text,
        r#"{"skill":"welcome-back","stage":"answered","why":"policy hello: the ask is skipped","allowed":true}"#
    );
    let mut later: Value = serde_json::from_str(&text).unwrap();
    later["future"] = json!(1);
    assert_eq!(serde_json::from_value::<SkillEvent>(later).unwrap(), event);
    for field in ["skill", "stage", "why"] {
        let mut without: Value = serde_json::from_str(&text).unwrap();
        without.as_object_mut().unwrap().remove(field);
        assert!(
            serde_json::from_value::<SkillEvent>(without).is_err(),
            "{field}"
        );
    }
    let mut unknown: Value = serde_json::from_str(&text).unwrap();
    unknown["stage"] = json!("dreamt");
    assert!(serde_json::from_value::<SkillEvent>(unknown).is_err());
}

#[test]
fn the_check_holds_the_name_and_allowed_to_answered() {
    let mut event = answered();
    event.skill = "Welcome Back".into();
    assert!(event.check().unwrap_err().0.contains("lowercase"));
    let mut event = answered();
    event.allowed = None;
    assert!(event.check().unwrap_err().0.contains("allowed"));
    let mut event = answered();
    event.stage = SkillStage::Done;
    assert!(event.check().unwrap_err().0.contains("allowed"));
    event.allowed = None;
    event.check().unwrap();
}

#[test]
fn the_topic_is_an_event_found_by_its_name() {
    let declared = declaration_of(SkillEvent::TOPIC).unwrap();
    assert_eq!(declared.type_name, SkillEvent::TYPE);
    assert_eq!(declared.kind, Kind::Event);
    assert_eq!(skills_topics().len(), 5);
    let declared = declaration_of(SkillTask::TOPIC).unwrap();
    assert_eq!(declared.type_name, SkillTask::TYPE);
    assert_eq!(declared.kind, Kind::Event);
}

fn news(stage: SkillTaskStage) -> SkillTask {
    use SkillTaskStage::{Failed, Held, Ran, Started};
    SkillTask {
        skill: "mail-check".into(),
        stage,
        run: matches!(stage, Started | Ran | Failed)
            .then_some("task-1795056147468-853891-0".into()),
        engine: (stage == Started).then_some("openclaw".into()),
        gate: (stage == Held).then_some("not alone".into()),
    }
}

/// #7873: a skill's run and its answer at its gate, by name, id, engine
/// and the gate's own reason: each field with its stages only.
#[test]
fn a_skill_task_carries_its_run_engine_and_gate_with_their_stages_only() {
    use SkillTaskStage::{Dropped, Failed, Held, Ran, Started, Told};
    for stage in [Started, Ran, Failed, Held, Told, Dropped] {
        news(stage).check().unwrap();
    }
    assert_eq!(
        serde_json::to_string(&news(Started)).unwrap(),
        r#"{"skill":"mail-check","stage":"started","run":"task-1795056147468-853891-0","engine":"openclaw"}"#
    );
    assert_eq!(
        serde_json::to_string(&news(Held)).unwrap(),
        r#"{"skill":"mail-check","stage":"held","gate":"not alone"}"#
    );
    let mut later: Value = serde_json::to_value(news(Told)).unwrap();
    later["future"] = json!(1);
    assert_eq!(
        serde_json::from_value::<SkillTask>(later).unwrap(),
        news(Told)
    );
    let mut wrong = news(Ran);
    wrong.engine = Some("openclaw".into());
    assert!(wrong.check().unwrap_err().0.contains("engine"));
    let mut wrong = news(Told);
    wrong.run = Some("task-1".into());
    assert!(wrong.check().unwrap_err().0.contains("run"));
    let mut wrong = news(Held);
    wrong.gate = None;
    assert!(wrong.check().unwrap_err().0.contains("gate"));
    let mut wrong = news(Held);
    wrong.gate = Some("She said: <b>hi</b>".into());
    assert!(wrong.check().unwrap_err().0.contains("gate"));
    let mut wrong = news(Started);
    wrong.run = Some("task 1; rm".into());
    assert!(wrong.check().unwrap_err().0.contains("run"));
    let mut wrong = news(Started);
    wrong.skill = "Mail Check".into();
    assert!(wrong.check().unwrap_err().0.contains("skill"));
}

/// #10709: the catalog is a kept value found by its name, and the lookup
/// takes the lamp's own folder before the developer folder.
#[test]
fn the_catalog_is_kept_and_finds_a_skill_by_its_tool_or_name() {
    let declared = declaration_of(SkillCatalog::TOPIC).unwrap();
    assert_eq!(declared.type_name, SkillCatalog::TYPE);
    assert_eq!(declared.kind, Kind::Latest);
    let declared = declaration_of(SkillHolds::TOPIC).unwrap();
    assert_eq!(declared.type_name, SkillHolds::TYPE);
    assert_eq!(declared.kind, Kind::Latest);
    let declared = declaration_of(SkillTools::TOPIC).unwrap();
    assert_eq!(declared.type_name, SkillTools::TYPE);
    assert_eq!(declared.kind, Kind::Latest);
    let skill = |name: &str, tool: Option<&str>, pushed: bool| CatalogSkill {
        name: name.into(),
        folder: format!("/var/lib/lampOS/skills/{name}"),
        pushed,
        loads: true,
        enabled: true,
        tool: tool.map(str::to_owned),
        ..CatalogSkill::default()
    };
    let catalog = SkillCatalog::fitted(vec![
        skill("dim-now", Some("dim_now"), false),
        skill("tea", Some("tea_time"), false),
        skill("tea-time", None, true),
    ]);
    assert_eq!(catalog.left_out, 0);
    assert_eq!(catalog.by_tool_or_name("dim_now").unwrap().name, "dim-now");
    assert_eq!(catalog.by_tool_or_name("tea_time").unwrap().name, "tea");
    assert_eq!(
        catalog.by_tool_or_name("tea-time").unwrap().name,
        "tea-time"
    );
    assert!(catalog.by_tool_or_name("nothing").is_none());
    let read: SkillCatalog =
        serde_json::from_slice(&serde_json::to_vec(&catalog).unwrap()).unwrap();
    assert_eq!(read, catalog);
}

/// #10709: a catalog too big for the bus loses its descriptions first, then
/// its last folders, counted; never more than the cap.
#[test]
fn a_catalog_too_big_for_the_bus_is_cut_and_counted() {
    let many = |count: usize, description: usize| {
        (0..count)
            .map(|at| CatalogSkill {
                name: format!("skill-{at}"),
                folder: format!("/var/lib/lampOS/skills/skill-{at}"),
                loads: true,
                description: "d".repeat(description),
                ..CatalogSkill::default()
            })
            .collect::<Vec<_>>()
    };
    let size = |catalog: &SkillCatalog| serde_json::to_vec(catalog).unwrap().len();
    let fits = SkillCatalog::fitted(many(50, 300));
    assert_eq!((fits.skills.len(), fits.left_out), (50, 0));
    assert!(
        fits.skills
            .iter()
            .all(|skill| skill.description.len() == 300)
    );
    let bare = SkillCatalog::fitted(many(300, 300));
    assert_eq!((bare.skills.len(), bare.left_out), (300, 0));
    assert!(bare.skills.iter().all(|skill| skill.description.is_empty()));
    let cut = SkillCatalog::fitted(many(2_000, 0));
    assert!(cut.left_out > 0);
    assert_eq!(cut.skills.len() + cut.left_out, 2_000);
    assert!(size(&cut) <= SkillCatalog::PAYLOAD_MOST);
}
