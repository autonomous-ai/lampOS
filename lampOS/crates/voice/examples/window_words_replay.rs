//! Offline synthetic-only arrival measurement using the production chat adapter.
//! Usage: window_words_replay FIXTURE.json; credentials are environment-only.
use lamp_voice::window_words::{DEADLINE, Verdict, judge_at};
use serde_json::{Value, json};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args()
        .nth(1)
        .ok_or("expected synthetic fixture")?;
    let fixture: Value = serde_json::from_slice(&std::fs::read(path)?)?;
    if fixture["synthetic"] != true {
        return Err("only synthetic scripted text is permitted".into());
    }
    let base = std::env::var("LAMP_SENSOR_RELAY_BASE")?;
    let key = std::env::var("LAMP_SENSOR_RELAY_KEY")?;
    let judge = judge_at(
        &format!("{}/api/v1/ai/v1/deepseek", base.trim_end_matches('/')),
        "deepseek-chat",
        &key,
    )?;
    let cases = fixture["cases"].as_array().ok_or("expected cases")?;
    if cases.len() > 100 {
        return Err("at most 100 cases".into());
    }
    for case in cases {
        let input = case["input"].clone();
        if input.to_string().len() > 40_000 {
            return Err("oversize input".into());
        }
        let ended = tokio::time::Instant::now();
        let result = tokio::time::timeout_at(ended + DEADLINE, judge(input)).await;
        let elapsed = ended.elapsed();
        let arrived = matches!(&result, Ok(Some(_))) && elapsed <= DEADLINE;
        let verdict = match result.ok().flatten().unwrap_or(Verdict::Unknown) {
            Verdict::Lamp => "lamp",
            Verdict::Room => "room",
            Verdict::Unknown => "unknown",
        };
        println!(
            "{}",
            json!({"id":case["id"], "arrived_within_1s":arrived, "verdict":verdict, "elapsed_ms":elapsed.as_micros() as f64 / 1000.0})
        );
    }
    Ok(())
}
