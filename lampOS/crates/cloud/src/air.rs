//! The app's air readout (`environment.status`, #9608) on this lamp's air
//! sensor. V1 answers it with HAL's environment snapshot
//! (`hal/drivers/environment/group.py`, `docs/mqtt.md` "environment.status");
//! this lamp has `lamp-air`'s newest `air/state` and its line in
//! `lamp/health`, and tells them in V1's shape, so the app shows the same
//! figures with no change of its own.
use lamp_msgs::{AirState, HealthItem, Level};
use serde_json::{Map, Value, json};

/// `air/state` comes every 5 s; a reading not said again this long is no
/// longer now (`lamp-control`'s `READING_STALE_US`). V1's 5 s would call
/// every other reading stale on a 5 s cadence.
pub const FRESH_MS: u64 = 15_000;

/// What `lamp-air` says on `diagnostics` with no sensor on the lamp
/// (`crates/air/src/watch.rs` `NOT_FITTED`), at `ok`.
const NOT_FITTED: &str = "not fitted";

/// V1's failure for a lamp without the environment capability
/// (`environment_handler.go`), which keeps the app's Environment card
/// hidden: a lamp with no air sensor answers it (the lead on #9608, 15:37).
pub const NO_SENSOR: &str = "environment capability not declared";

/// The sensor V1 names as the source of each metric on a Pro lamp.
const SOURCE: &str = "sen63c";

/// V1's nine metrics, in V1's order (`hal/drivers/environment/registry.py`).
const METRICS: [&str; 9] = [
    "pm1_0_ug_m3",
    "pm2_5_ug_m3",
    "pm4_0_ug_m3",
    "pm10_ug_m3",
    "humidity_pct",
    "temperature_c",
    "voc_index",
    "nox_index",
    "co2_ppm",
];

/// Each of [`METRICS`] as `air` reads it (`None`: not known), the
/// sensor's f32 told to a tenth as `lamp-control` tells it (never
/// 12.300000190734863). SEN63C has no VOC or NOx: null on V1 too.
fn values(air: &AirState) -> [Option<f64>; 9] {
    let tenth = |value: Option<f32>| value.map(|value| (f64::from(value) * 10.0).round() / 10.0);
    [
        tenth(air.pm1_0),
        tenth(air.pm2_5),
        tenth(air.pm4_0),
        tenth(air.pm10),
        tenth(air.humidity),
        tenth(air.temperature),
        None,
        None,
        air.co2_ppm.map(f64::from),
    ]
}

/// Whether this lamp's sensor can say `metric` at all.
fn measured(metric: &str) -> bool {
    !matches!(metric, "voc_index" | "nox_index")
}

/// The snapshot for the app: `reading` is the newest `air/state` with
/// when it was taken (ms since 1970) and how old it is now (ms), if one
/// was read; `health` is `lamp/health`'s `air` item, if it has one. A lamp
/// whose `lamp-air` says no sensor is fitted answers [`NO_SENSOR`].
pub fn status(
    reading: Option<(&AirState, u64, u64)>,
    health: Option<&HealthItem>,
) -> Result<Value, String> {
    if health.is_some_and(|item| item.message.starts_with(NOT_FITTED)) {
        return Err(NO_SENSOR.to_owned());
    }
    let fresh = reading.filter(|(_, _, age_ms)| *age_ms <= FRESH_MS);
    let mut sample = Map::new();
    let mut sources = Map::new();
    let mut stamps = Map::new();
    let mut unknown = false;
    for name in METRICS {
        sample.insert(name.to_owned(), Value::Null);
    }
    sample.insert("timestamp".to_owned(), Value::Null);
    if let Some((air, at_unix_ms, _)) = fresh {
        let at_s = at_unix_ms as f64 / 1000.0;
        for (name, value) in METRICS.into_iter().zip(values(air)) {
            if !measured(name) {
                continue;
            }
            match value {
                Some(value) => {
                    sample.insert(name.to_owned(), json!(value));
                    stamps.insert(name.to_owned(), json!(at_s));
                }
                None => unknown = true,
            }
        }
        if !stamps.is_empty() {
            sample.insert("timestamp".to_owned(), json!(at_s));
        }
    }
    let ready = !stamps.is_empty();
    for name in METRICS.into_iter().filter(|name| measured(name)) {
        sources.insert(name.to_owned(), json!(SOURCE));
    }
    let warning = health
        .filter(|item| matches!(item.level, Level::Warn | Level::Error) && !item.message.is_empty())
        .map(|item| item.message.clone());
    let state = if ready {
        "ready"
    } else if warning.is_some() {
        "error"
    } else {
        "starting"
    };
    Ok(json!({
        "enabled": true,
        "state": state,
        "stale": !ready,
        "partial": ready && unknown,
        "last_error": warning,
        "sample": sample,
        "age_s": fresh.filter(|_| ready).map(|(_, _, age_ms)| age_ms as f64 / 1000.0),
        "sources": sources,
        "metric_timestamps": stamps,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn air() -> AirState {
        AirState {
            pm1_0: Some(6.1),
            pm2_5: Some(12.3),
            pm4_0: Some(14.0),
            pm10: Some(15.2),
            humidity: Some(38.4),
            temperature: Some(33.9),
            co2_ppm: Some(812),
            feel: lamp_msgs::AirFeel::Fine,
        }
    }

    fn item(level: Level, message: &str) -> HealthItem {
        HealthItem {
            name: "air".into(),
            level,
            message: message.into(),
            age_ms: 1_000,
        }
    }

    #[test]
    fn a_fresh_reading_is_ready_in_v1s_shape_each_value_to_a_tenth() {
        let told = status(
            Some((&air(), 1_764_000_000_000, 4_000)),
            Some(&item(Level::Ok, "")),
        )
        .unwrap();
        assert_eq!(told["state"], "ready");
        assert_eq!(told["enabled"], true);
        assert_eq!(told["stale"], false);
        assert_eq!(told["partial"], false);
        assert_eq!(told["last_error"], Value::Null);
        assert_eq!(told["age_s"], 4.0);
        assert_eq!(
            told["sample"]["pm2_5_ug_m3"], 12.3,
            "never 12.300000190734863"
        );
        assert_eq!(told["sample"]["co2_ppm"], 812.0);
        assert_eq!(told["sample"]["temperature_c"], 33.9);
        assert_eq!(told["sample"]["voc_index"], Value::Null);
        assert_eq!(told["sample"]["nox_index"], Value::Null);
        assert_eq!(told["sample"]["timestamp"], 1_764_000_000.0);
        assert_eq!(told["sources"]["co2_ppm"], "sen63c");
        assert!(told["sources"].get("voc_index").is_none());
        assert_eq!(told["metric_timestamps"]["pm10_ug_m3"], 1_764_000_000.0);
        // V1's nine metrics and the timestamp, always, null or not.
        assert_eq!(told["sample"].as_object().unwrap().len(), 10);
    }

    #[test]
    fn a_value_the_sensor_does_not_know_yet_is_null_and_the_reading_partial() {
        let mut half = air();
        half.co2_ppm = None;
        let told = status(Some((&half, 1_764_000_000_000, 1_000)), None).unwrap();
        assert_eq!(told["state"], "ready");
        assert_eq!(told["partial"], true);
        assert_eq!(told["sample"]["co2_ppm"], Value::Null);
        assert!(told["metric_timestamps"].get("co2_ppm").is_none());
    }

    #[test]
    fn a_reading_older_than_fifteen_seconds_is_stale_with_every_value_null() {
        let told = status(
            Some((&air(), 1_764_000_000_000, FRESH_MS + 1)),
            Some(&item(Level::Ok, "")),
        )
        .unwrap();
        assert_eq!(told["state"], "starting");
        assert_eq!(told["stale"], true);
        assert_eq!(told["age_s"], Value::Null);
        assert_eq!(told["sample"]["pm2_5_ug_m3"], Value::Null);
        assert_eq!(told["metric_timestamps"], json!({}));
    }

    #[test]
    fn a_lamp_with_no_sensor_answers_as_v1_without_the_capability() {
        let fitted = item(
            Level::Ok,
            "not fitted: no air sensor has answered since start",
        );
        assert_eq!(status(None, Some(&fitted)), Err(NO_SENSOR.to_owned()));
        // Even with an old reading kept on the bus from before.
        assert_eq!(
            status(Some((&air(), 1_764_000_000_000, 1_000)), Some(&fitted)),
            Err(NO_SENSOR.to_owned())
        );
    }

    #[test]
    fn a_sensor_that_fails_is_an_error_with_its_words() {
        let why = "the air sensor answered but gives no reading";
        let told = status(None, Some(&item(Level::Warn, why))).unwrap();
        assert_eq!(told["state"], "error");
        assert_eq!(told["enabled"], true);
        assert_eq!(told["last_error"], why);
        assert_eq!(told["stale"], true);
    }

    #[test]
    fn nothing_heard_yet_is_starting() {
        let told = status(None, None).unwrap();
        assert_eq!(told["state"], "starting");
        assert_eq!(told["enabled"], true);
    }
}
