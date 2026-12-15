//! Native weather skill for the fallback forecast. The caller supplies HTTPS
//! transport. No transcript, account, or place name is needed here.
use serde_json::{Value, json};
use std::time::Duration;

/// How the lamp names itself to MET Norway, as its terms ask of every
/// client: the program, its version and where it is from.
pub const USER_AGENT: &str = concat!(
    "lampOS/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/autonomous-ai/lampOS)"
);
const LOCATIONFORECAST: &str = "https://api.met.no/weatherapi/locationforecast/2.0/compact";
/// Share of the six-second call reserved for the fallback.
pub const LEFT_FOR_IT: Duration = Duration::from_millis(2300);
/// The days of the forecast said, today's first, as Open-Meteo's 7.
const DAYS: i64 = 7;

/// How the primary forecast failed, independent of the HTTP client.
#[derive(Clone, Copy, Debug)]
pub enum Failure {
    Unreachable,
    Timeout,
    Http(u16),
    Other,
}

/// A client error, quota response or malformed answer must not trigger a
/// second provider request.
pub fn backs_up(error: Failure) -> bool {
    matches!(
        error,
        Failure::Timeout | Failure::Unreachable | Failure::Http(500..=599)
    )
}

/// Ask once on an eligible failure. The host supplies a deadline-bound
/// transport and its local offset. A declined fallback performs no I/O.
pub async fn forecast<E: std::fmt::Display, F: Future<Output = Result<Value, E>>>(
    failure: Failure,
    coordinates: (f64, f64),
    now: i64,
    offset: impl FnOnce(i64) -> i64,
    fetch: impl FnOnce(String) -> F,
) -> Option<Result<Value, String>> {
    if !backs_up(failure) {
        return None;
    }
    let Some(request) = url(coordinates.0, coordinates.1) else {
        return Some(Err("no forecast request".into()));
    };
    Some(match fetch(request).await {
        Ok(answer) => as_open_meteo(&answer, offset(now), now)
            .ok_or_else(|| "its answer was not read".to_owned()),
        Err(error) => Err(error.to_string()),
    })
}

/// MET accepts only the two rounded coordinates.
pub fn url(latitude: f64, longitude: f64) -> Option<String> {
    if !(-90.0..=90.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
        return None;
    }
    Some(format!(
        "{LOCATIONFORECAST}?lat={latitude:.4}&lon={longitude:.4}"
    ))
}

/// The days since 1 January 1970 of a `YYYY-MM-DD` date, as the forecast
/// dates its days (Hinnant's `days_from_civil`).
pub fn day_number(date: &str) -> Option<i64> {
    let mut parts = date.splitn(3, '-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    Some(era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468)
}

/// A MET symbol (`partlycloudy_day`, its `_day`, `_night` or
/// `_polartwilight` aside) as the WMO code whose words Open-Meteo's forecast
/// is said in (`sky`), so either service says a sky in the same
/// words. Any thunder is thunderstorms; sleet, which no WMO code Open-Meteo
/// gives names, is snow as the wintry one of the two; a symbol not known is
/// -1, mixed weather, and the least severe of a day's.
pub fn code(symbol: &str) -> i64 {
    let name = symbol.split('_').next().unwrap_or(symbol);
    if name.contains("thunder") {
        return 95;
    }
    match name {
        "clearsky" => 0,
        "fair" => 1,
        "partlycloudy" => 2,
        "cloudy" => 3,
        "fog" => 45,
        "lightrain" => 61,
        "rain" => 63,
        "heavyrain" => 65,
        "lightsleet" | "lightsleetshowers" | "lightsnow" | "lightsnowshowers" => 71,
        "sleet" | "sleetshowers" | "snow" | "snowshowers" => 73,
        "heavysleet" | "heavysleetshowers" | "heavysnow" | "heavysnowshowers" => 75,
        "lightrainshowers" => 80,
        "rainshowers" => 81,
        "heavyrainshowers" => 82,
        _ => -1,
    }
}

/// The periods ahead of a point MET gives, the shortest first.
const WINDOWS: [&str; 3] = ["next_1_hours", "next_6_hours", "next_12_hours"];

/// Seconds since 1970 (UTC) of MET's `2026-10-20T05:00:00Z`.
fn unix_of(time: &str) -> Option<i64> {
    let (date, clock) = time.strip_suffix('Z')?.split_once('T')?;
    let mut parts = clock.splitn(3, ':').map(|part| part.parse::<i64>().ok());
    let (hour, minute) = (parts.next()??, parts.next()??);
    let second = match parts.next() {
        Some(second) => second?,
        None => 0,
    };
    Some(day_number(date)? * 86_400 + hour * 3_600 + minute * 60 + second)
}

/// A point's sky: its shortest period's symbol as a WMO [`code`].
fn sky_of(data: &Value) -> Option<i64> {
    WINDOWS
        .iter()
        .find_map(|window| data[*window]["summary"]["symbol_code"].as_str())
        .map(code)
}

/// The rain a point gives until the next, in mm: its next hour's while the
/// next point is under 6 hours on (MET's hourly points), else its next 6
/// hours' (the six-hourly ones, and the last), else its next hour's.
fn rain_until_next(data: &Value, gap: Option<i64>) -> Option<f64> {
    let amount = |window: &str| data[window]["details"]["precipitation_amount"].as_f64();
    match gap {
        Some(gap) if gap < 6 * 3_600 => amount("next_1_hours"),
        _ => amount("next_6_hours").or_else(|| amount("next_1_hours")),
    }
}

/// MET's answer in Open-Meteo's shape, as `forecast_url` asks it,
/// at `now` (seconds since 1970 UTC) with the lamp `offset` seconds east
/// of UTC: `utc_offset_seconds` the lamp's, so its days are the lamp's own
/// as `place_day` tells them; `current` from the last point at or
/// before now (else the first): its temperature, its humidity and its
/// next hour's sky; and from today, at most [`DAYS`] days of `daily`, each
/// of the points on that day: its low and high (the points' and their next
/// 6 hours' own), its most severe sky (the highest code, as Open-Meteo's
/// daily `weather_code`), its highest chance of rain where MET gives one
/// (`probability_of_precipitation`, the `complete` answer's) and its rain
/// in mm. A field MET leaves out is left out (`null`), and what is said
/// leaves it out too. `None` for an answer with no points.
pub fn as_open_meteo(answer: &Value, offset: i64, now: i64) -> Option<Value> {
    let points: Vec<(i64, &Value)> = answer["properties"]["timeseries"]
        .as_array()?
        .iter()
        .filter_map(|point| Some((unix_of(point["time"].as_str()?)?, &point["data"])))
        .collect();
    let &(_, data) = points
        .iter()
        .rev()
        .find(|(at, _)| *at <= now)
        .or_else(|| points.first())?;
    let instant = &data["instant"]["details"];
    let mut current = json!({});
    if let Some(temperature) = instant["air_temperature"].as_f64() {
        current["temperature_2m"] = json!(temperature);
    }
    if let Some(code) = sky_of(data) {
        current["weather_code"] = json!(code);
    }
    if let Some(humidity) = instant["relative_humidity"].as_f64() {
        current["relative_humidity_2m"] = json!(humidity.round() as i64);
    }
    let day_of = |at: i64| (at + offset).div_euclid(86_400);
    let today = day_of(now);
    let mut daily: [Vec<Value>; 6] = Default::default();
    for day in today..today + DAYS {
        let rows: Vec<usize> = (0..points.len())
            .filter(|&at| day_of(points[at].0) == day)
            .collect();
        if rows.is_empty() {
            break;
        }
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut sky, mut chance, mut rain) = (None::<i64>, None::<f64>, None::<f64>);
        for &row in &rows {
            let data = points[row].1;
            let six = &data["next_6_hours"]["details"];
            for degrees in [
                &data["instant"]["details"]["air_temperature"],
                &six["air_temperature_min"],
                &six["air_temperature_max"],
            ]
            .into_iter()
            .filter_map(Value::as_f64)
            {
                low = low.min(degrees);
                high = high.max(degrees);
            }
            if let Some(code) = sky_of(data) {
                sky = Some(sky.map_or(code, |sky| sky.max(code)));
            }
            for percent in WINDOWS.iter().filter_map(|window| {
                data[*window]["details"]["probability_of_precipitation"].as_f64()
            }) {
                chance = Some(chance.map_or(percent, |chance| chance.max(percent)));
            }
            let gap = points.get(row + 1).map(|(next, _)| next - points[row].0);
            if let Some(amount) = rain_until_next(data, gap) {
                rain = Some(rain.unwrap_or(0.0) + amount);
            }
        }
        let (year, month, date) = lamp_local_time::civil(day);
        let degrees = |value: f64| value.is_finite().then_some(value);
        for (column, value) in daily.iter_mut().zip([
            json!(format!("{year:04}-{month:02}-{date:02}")),
            json!(sky),
            json!(degrees(high)),
            json!(degrees(low)),
            json!(chance.map(|chance| chance.round() as i64)),
            json!(rain),
        ]) {
            column.push(value);
        }
    }
    let [time, weather_code, high, low, chance, rain] = daily;
    Some(json!({
        "utc_offset_seconds": offset,
        "current": current,
        "daily": {
            "time": time,
            "weather_code": weather_code,
            "temperature_2m_max": high,
            "temperature_2m_min": low,
            "precipitation_probability_max": chance,
            "precipitation_sum": rain
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_provider_outage_requests_another_forecast() {
        for status in [400, 429, 499, 500, 503, 599, 600] {
            assert_eq!(
                backs_up(Failure::Http(status)),
                (500..=599).contains(&status)
            );
        }
        assert!(backs_up(Failure::Timeout));
        assert!(backs_up(Failure::Unreachable));
        assert!(!backs_up(Failure::Other));
    }

    #[test]
    fn the_request_only_contains_rounded_valid_coordinates() {
        assert_eq!(
            url(21.0245123, 105.84117),
            Some(format!("{LOCATIONFORECAST}?lat=21.0245&lon=105.8412"))
        );
        assert!(url(f64::NAN, 0.0).is_none());
        assert!(url(0.0, 181.0).is_none());
    }
}
