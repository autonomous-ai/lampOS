//! Identical bytes go to the migration guard and both pinned reader builds.
use serde_json::json;

pub fn cases(part: &str) -> Vec<(String, String, bool)> {
    let id = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let (field, schema, mut valid) = match part {
        "schedule" => (
            "items",
            2,
            json!({
                "schema":2,"store_id":id,"revision":0,"next_id":2,"items":[]
            }),
        ),
        "tasks" => (
            "tasks",
            9,
            json!({
                "schema":9,"store_id":id,"session_id":id,"revision":0,
                "next_task_id":2,"next_read_id":1,"next_observation_id":1,"next_claim_id":1,
                "saved_at":{"session_id":id,"boot_id":"fixture","revision":0,"monotonic_ms":0},
                "tasks":[]
            }),
        ),
        _ => unreachable!(),
    };
    let mut out = vec![
        ("empty".into(), valid.to_string(), true),
        (
            "missing header".into(),
            json!({"schema":schema,(field):[]}).to_string(),
            false,
        ),
    ];
    for (key, value) in valid.as_object().unwrap() {
        let mut missing = valid.clone();
        missing.as_object_mut().unwrap().remove(key);
        out.push((format!("missing {key}"), missing.to_string(), false));
        let duplicate = format!(r#"{{"{key}":{value},{}"#, &valid.to_string()[1..]);
        out.push((format!("duplicate {key}"), duplicate, false));
    }
    let mut bad = valid.clone();
    bad["schema"] = json!(schema + 1);
    out.push(("future schema".into(), bad.to_string(), false));
    let mut bad_id = valid.clone();
    bad_id["store_id"] = json!("bad");
    out.push(("invalid store id".into(), bad_id.to_string(), false));
    let mut zero = valid.clone();
    zero[if part == "tasks" {
        "next_task_id"
    } else {
        "next_id"
    }] = json!(0);
    out.push(("zero counter".into(), zero.to_string(), false));
    if part == "tasks" {
        let mut inconsistent = valid.clone();
        inconsistent["saved_at"]["revision"] = json!(1);
        out.push(("audit mismatch".into(), inconsistent.to_string(), false));
        out.push((
            "duplicate audit field".into(),
            valid.to_string().replace(
                r#""monotonic_ms":0"#,
                r#""monotonic_ms":0,"monotonic_ms":0"#,
            ),
            false,
        ));
    }
    valid[field] = json!([{"id":1,"future_kind":true}]);
    valid["last_receipt"] = json!({"future_cache":true});
    valid["extra_field"] = json!(1);
    out.push(("unknown row and receipt".into(), valid.to_string(), true));
    out
}
