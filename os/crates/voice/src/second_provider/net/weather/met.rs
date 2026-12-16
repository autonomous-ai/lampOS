//! Voice transport adapter for the native weather skill.
use super::super::{Error, OPENING, public::get_public_json_as};
use super::Fetch;
use lamp_weather_skill::Failure;
pub use lamp_weather_skill::{LEFT_FOR_IT, USER_AGENT, as_open_meteo, code, url};
use std::sync::Arc;

/// The lamp's offset east of UTC, in seconds, at a time (seconds since
/// 1970 UTC): the lamp's own zone on the lamp, a set one in a test.
pub type Offset = Arc<dyn Fn(i64) -> i64 + Send + Sync>;

/// The lamp's own zone (`crate::local_time::system`), UTC while it can't be
/// read.
pub fn lamp_offset() -> Offset {
    Arc::new(|now| {
        let at = u64::try_from(now)
            .ok()
            .and_then(|now| now.checked_mul(1_000));
        crate::local_time::system()
            .zip(at)
            .map_or(0, |(zone, at)| i64::from(zone.offset_minutes_at(at)) * 60)
    })
}

/// MET Norway's answers, fetched over HTTPS as Open-Meteo's are
/// (`net::public`), each try naming the lamp ([`USER_AGENT`]).
pub fn met_norway() -> Fetch {
    Arc::new(|url, open_within| {
        Box::pin(async move { get_public_json_as(&url, open_within, USER_AGENT).await })
    })
}

/// Classify transport failures without passing request details to the skill.
pub(super) fn failure(error: &Error) -> Failure {
    match error {
        Error::Timeout(_) => Failure::Timeout,
        Error::Transport(OPENING | "address") => Failure::Unreachable,
        Error::Status(status) => Failure::Http(*status),
        _ => Failure::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Day, Weather, day_number, said_for, sky};
    use super::*;
    use serde_json::{Value, json};
    use std::sync::Mutex;
    use std::time::Duration;
    use tokio::time::Instant;

    /// Seven hours east of UTC, as Hanoi.
    const OFFSET: i64 = 25_200;

    /// Seconds since 1970 (UTC) at `hour` UTC on `date`.
    fn utc(date: &str, hour: i64) -> i64 {
        day_number(date).unwrap() * 86_400 + hour * 3_600
    }

    /// Noon on Tuesday 20 Oct 2026 in Hanoi: 05:00 UTC.
    fn noon() -> i64 {
        utc("2026-10-20", 5)
    }

    /// One of MET's periods ahead of a point: its symbol and details.
    fn period(symbol: &str, details: Value) -> Value {
        json!({"summary": {"symbol_code": symbol}, "details": details})
    }

    /// MET's compact answer for Hanoi from noon on Tuesday 20 Oct 2026, as
    /// it gives one: hourly, then six-hourly. Today (Hanoi's Tuesday) 26 to
    /// 33°C with light showers and 2 mm of rain; tomorrow 25 to 31°C with
    /// thunder and 5.6 mm. With `chances`, the probabilities of rain the
    /// `complete` answer adds: 40% and 60%.
    fn met_hanoi(chances: bool) -> Value {
        let chance = |percent: f64| {
            if chances { json!(percent) } else { Value::Null }
        };
        let point = |time: &str, instant: Value, data: Value| {
            let mut data = data;
            data["instant"] = json!({"details": instant});
            json!({"time": time, "data": data})
        };
        json!({
            "type": "Feature",
            "geometry": {"type": "Point", "coordinates": [105.8412, 21.0245, 15]},
            "properties": {
                "meta": {"updated_at": "2026-10-20T04:31:12Z",
                         "units": {"air_temperature": "celsius", "precipitation_amount": "mm"}},
                "timeseries": [
                    point("2026-10-20T05:00:00Z",
                          json!({"air_temperature": 31.2, "relative_humidity": 70.4}),
                          json!({"next_1_hours": period("partlycloudy_day", json!({"precipitation_amount": 0.0})),
                                 "next_6_hours": period("partlycloudy_day", json!({
                                     "air_temperature_max": 33.1, "air_temperature_min": 30.5,
                                     "precipitation_amount": 0.4}))})),
                    point("2026-10-20T06:00:00Z",
                          json!({"air_temperature": 33.0, "relative_humidity": 64.0}),
                          json!({"next_1_hours": period("lightrainshowers_day", json!({"precipitation_amount": 0.4})),
                                 "next_6_hours": period("rainshowers_day", json!({
                                     "air_temperature_max": 33.4, "air_temperature_min": 27.0,
                                     "precipitation_amount": 2.0,
                                     "probability_of_precipitation": chance(40.0)}))})),
                    point("2026-10-20T12:00:00Z",
                          json!({"air_temperature": 28.0}),
                          json!({"next_6_hours": period("cloudy", json!({
                                     "air_temperature_max": 28.0, "air_temperature_min": 26.0,
                                     "precipitation_amount": 0.0}))})),
                    point("2026-10-20T18:00:00Z",
                          json!({"air_temperature": 25.6}),
                          json!({"next_6_hours": period("clearsky_night", json!({
                                     "air_temperature_max": 26.0, "air_temperature_min": 25.0,
                                     "precipitation_amount": 0.0}))})),
                    point("2026-10-21T00:00:00Z",
                          json!({"air_temperature": 25.1}),
                          json!({"next_6_hours": period("fair_day", json!({"precipitation_amount": 0.0}))})),
                    point("2026-10-21T06:00:00Z",
                          json!({"air_temperature": 30.2}),
                          json!({"next_6_hours": period("rainandthunder", json!({
                                     "air_temperature_max": 31.4, "air_temperature_min": 25.1,
                                     "precipitation_amount": 5.6,
                                     "probability_of_precipitation": chance(60.0)}))})),
                    point("2026-10-21T12:00:00Z",
                          json!({"air_temperature": 27.0}),
                          json!({"next_6_hours": period("cloudy", json!({"precipitation_amount": 0.0}))}))
                ]
            }
        })
    }

    /// Open-Meteo's answer for the same weather in Hanoi: no feeling, as
    /// MET gives none.
    fn open_meteo_hanoi() -> Value {
        json!({
            "utc_offset_seconds": OFFSET, "timezone": "Asia/Bangkok",
            "current": {"temperature_2m": 31.2, "relative_humidity_2m": 70, "weather_code": 2},
            "daily": {
                "time": ["2026-10-20", "2026-10-21"],
                "weather_code": [80, 95],
                "temperature_2m_max": [33.4, 31.4],
                "temperature_2m_min": [26.0, 25.0],
                "precipitation_probability_max": [40, 60]
            }
        })
    }

    fn today() -> Option<i64> {
        day_number("2026-10-20")
    }

    /// MET's answer is said now, today and tomorrow as Open-Meteo's is:
    /// the hour's temperature, sky and humidity; each day's low and high,
    /// its most severe sky and its rain, from the lamp's own days.
    #[test]
    fn mets_answer_is_said_now_today_and_tomorrow() {
        let forecast = as_open_meteo(&met_hanoi(false), OFFSET, noon()).expect("read");
        assert_eq!(forecast["utc_offset_seconds"], OFFSET);
        assert_eq!(
            said_for(&forecast, "Hanoi", Day::Ahead, today()).as_deref(),
            Some(
                "In Hanoi now: 31°C, partly cloudy, humidity 70%. \
                 Today, Tuesday, 26 to 33°C, light showers, 2 mm of rain. \
                 Tomorrow, Wednesday, 25 to 31°C, thunderstorms, 5.6 mm of rain."
            )
        );
        assert_eq!(
            said_for(&forecast, "Hanoi", Day::Tomorrow, today()).as_deref(),
            Some("In Hanoi: Tomorrow, Wednesday, 25 to 31°C, thunderstorms, 5.6 mm of rain.")
        );
        // Half an hour on, the hour's point is still the weather now.
        let later = as_open_meteo(&met_hanoi(false), OFFSET, noon() + 1_800).unwrap();
        assert_eq!(later["current"], forecast["current"]);
    }

    /// A field MET leaves out is left out of what is said: no humidity, no
    /// humidity said; no temperature now, nothing now but the days still;
    /// no symbol in a day, that day not said; no timeseries, no answer.
    #[test]
    fn a_field_met_leaves_out_is_left_out() {
        let mut answer = met_hanoi(false);
        let points = &mut answer["properties"]["timeseries"];
        points[0]["data"]["instant"]["details"]
            .as_object_mut()
            .unwrap()
            .remove("relative_humidity");
        let forecast = as_open_meteo(&answer, OFFSET, noon()).unwrap();
        let said = said_for(&forecast, "Hanoi", Day::Today, today()).unwrap();
        assert!(
            said.starts_with("In Hanoi now: 31°C, partly cloudy. Today"),
            "{said}"
        );
        let mut answer = met_hanoi(false);
        answer["properties"]["timeseries"][0]["data"]["instant"]["details"]
            .as_object_mut()
            .unwrap()
            .remove("air_temperature");
        let forecast = as_open_meteo(&answer, OFFSET, noon()).unwrap();
        assert_eq!(said_for(&forecast, "Hanoi", Day::Ahead, today()), None);
        assert!(said_for(&forecast, "Hanoi", Day::Tomorrow, today()).is_some());
        let mut answer = met_hanoi(false);
        for at in 3..7 {
            for window in ["next_1_hours", "next_6_hours"] {
                if let Some(window) =
                    answer["properties"]["timeseries"][at]["data"][window].as_object_mut()
                {
                    window.remove("summary");
                }
            }
        }
        let forecast = as_open_meteo(&answer, OFFSET, noon()).unwrap();
        assert_eq!(said_for(&forecast, "Hanoi", Day::Tomorrow, today()), None);
        assert_eq!(
            as_open_meteo(&json!({"properties": {}}), OFFSET, noon()),
            None
        );
        assert_eq!(as_open_meteo(&json!("nonsense"), OFFSET, noon()), None);
    }

    /// The same weather from either service is said in the same sentence.
    #[test]
    fn the_same_weather_from_both_services_is_said_the_same() {
        let met = as_open_meteo(&met_hanoi(true), OFFSET, noon()).unwrap();
        for day in [
            Day::Ahead,
            Day::Today,
            Day::Tomorrow,
            Day::Weekday("Wednesday"),
        ] {
            let from_met = said_for(&met, "Hanoi, Vietnam", day, today());
            assert!(from_met.is_some(), "{day:?}");
            assert_eq!(
                from_met,
                said_for(&open_meteo_hanoi(), "Hanoi, Vietnam", day, today()),
                "{day:?}"
            );
        }
    }

    /// MET's symbols in the words Open-Meteo's codes are said in.
    #[test]
    fn mets_symbols_are_said_in_open_meteos_words() {
        for (symbol, words) in [
            ("clearsky_day", "clear"),
            ("clearsky_night", "clear"),
            ("fair_polartwilight", "mainly clear"),
            ("partlycloudy_night", "partly cloudy"),
            ("cloudy", "overcast"),
            ("fog", "foggy"),
            ("lightrain", "light rain"),
            ("rain", "rain"),
            ("heavyrain", "heavy rain"),
            ("lightrainshowers_day", "light showers"),
            ("rainshowers_night", "showers"),
            ("heavyrainshowers_day", "heavy showers"),
            ("lightsleet", "snow"),
            ("heavysleetshowers_day", "snow"),
            ("snow", "snow"),
            ("lightsnowshowers_night", "snow"),
            ("rainandthunder", "thunderstorms"),
            ("lightssnowshowersandthunder_day", "thunderstorms"),
            ("heavysleetandthunder", "thunderstorms"),
            ("something_new", "mixed weather"),
        ] {
            assert_eq!(sky(code(symbol)), words, "{symbol}");
        }
    }

    /// The request carries the coordinates alone, to 4 decimals, and names
    /// the lamp as MET's terms ask.
    #[tokio::test]
    async fn the_request_carries_coordinates_alone_and_names_the_lamp() {
        assert_eq!(
            url(21.024_512_3, 105.841_17).as_deref(),
            Some(
                "https://api.met.no/weatherapi/locationforecast/2.0/compact?lat=21.0245&lon=105.8412"
            )
        );
        assert_eq!(
            url(-33.868_82, -151.209_3).as_deref(),
            Some(
                "https://api.met.no/weatherapi/locationforecast/2.0/compact?lat=-33.8688&lon=-151.2093"
            )
        );
        assert!(
            USER_AGENT.starts_with("lampOS/") && USER_AGENT.contains(env!("CARGO_PKG_VERSION"))
        );
        let (base, heads) = met_stub(met_hanoi(false).to_string()).await;
        let answered = (met_norway())(
            format!("{base}/weatherapi/locationforecast/2.0/compact?lat=21.0245&lon=105.8412"),
            super::super::super::public::OPEN_WITHIN,
        )
        .await;
        assert!(answered.is_ok(), "{answered:?}");
        let heads = heads.lock().unwrap();
        let agent = heads[0].lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("user-agent")
                .then(|| value.trim().to_owned())
        });
        assert_eq!(agent.as_deref(), Some(USER_AGENT), "{}", heads[0]);
    }

    /// A local server answering every request with `body`, keeping each
    /// request's head.
    async fn met_stub(body: String) -> (String, Arc<Mutex<Vec<String>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let heads = Arc::new(Mutex::new(Vec::new()));
        let kept = heads.clone();
        let body: Arc<str> = body.into();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let (body, kept) = (body.clone(), kept.clone());
                tokio::spawn(async move {
                    let mut read = Vec::new();
                    let mut buffer = [0u8; 1024];
                    while !read.windows(4).any(|end| end == b"\r\n\r\n") {
                        match socket.read(&mut buffer).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => read.extend_from_slice(&buffer[..n]),
                        }
                    }
                    kept.lock()
                        .unwrap()
                        .push(String::from_utf8_lossy(&read).into_owned());
                    let answer = format!(
                        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(answer.as_bytes()).await;
                });
            }
        });
        (format!("http://{address}"), heads)
    }

    /// Open-Meteo's geocoding for Hanoi, as it answers.
    fn hanoi_found() -> Value {
        json!({"results": [{"id": 1, "name": "Hanoi", "latitude": 21.0245,
                            "longitude": 105.84117, "country": "Vietnam"}]})
    }

    /// Open-Meteo for the whole call: Hanoi found after 1.2 s, as on
    /// lamp-9adf on 18 Nov (#7593), then its forecast host's one address
    /// never opening, with no other way to it.
    fn open_meteo_dead() -> Fetch {
        Arc::new(|url: String, open_within| {
            Box::pin(async move {
                if url.contains("geocoding-api") {
                    tokio::time::sleep(Duration::from_millis(1200)).await;
                    return Ok(hanoi_found());
                }
                super::super::super::public::tests::one_address_dead(
                    open_meteo_hanoi().to_string(),
                    open_within,
                    false,
                )
                .await
            })
        })
    }

    fn at_noon() -> super::super::Clock {
        Arc::new(noon)
    }

    fn hanoi_offset() -> Offset {
        Arc::new(|_| OFFSET)
    }

    /// The whole call with Open-Meteo's forecast unreachable: with MET up
    /// its forecast comes within the 6 s, said as Open-Meteo's own would be
    /// had it come; with MET dead too the weather is unreached, still
    /// within them.
    #[tokio::test]
    async fn open_meteo_unreached_is_answered_from_met_within_six_seconds() {
        let (base, heads) = met_stub(met_hanoi(true).to_string()).await;
        let met_up: Fetch = Arc::new(move |url: String, open_within| {
            let url = url.replace("https://api.met.no", &base);
            Box::pin(async move { (met_norway())(url, open_within).await })
        });
        let met_dead: Fetch = Arc::new(|_, open_within| {
            Box::pin(super::super::super::public::tests::one_address_dead(
                met_hanoi(true).to_string(),
                open_within,
                false,
            ))
        });
        let backed =
            Weather::new(None, open_meteo_dead(), at_noon()).with_backup(met_up, hanoi_offset());
        let both_dead =
            Weather::new(None, open_meteo_dead(), at_noon()).with_backup(met_dead, hanoi_offset());
        let asked = Instant::now();
        let ((reached, reached_in), (unreached, unreached_in)) = tokio::join!(
            async {
                let answered = backed.answer(&json!({"place": "Hanoi"})).await;
                (answered, asked.elapsed())
            },
            async {
                let answered = both_dead.answer(&json!({"place": "Hanoi"})).await;
                (answered, asked.elapsed())
            },
        );
        assert!(reached_in < super::super::WITHIN, "{reached_in:?}");
        assert!(
            reached
                .how
                .starts_with("the forecast came from the backup service after ")
                && reached.how.ends_with(" ms"),
            "{}",
            reached.how
        );
        assert!(!reached.how.contains("Hanoi"), "{}", reached.how);
        let said = said_for(&open_meteo_hanoi(), "Hanoi, Vietnam", Day::Ahead, today()).unwrap();
        assert_eq!(
            reached.told,
            json!({"place": "Hanoi, Vietnam", "weather": said})
        );
        let heads = heads.lock().unwrap();
        assert_eq!(heads.len(), 1);
        assert!(
            heads[0].starts_with(
                "GET /weatherapi/locationforecast/2.0/compact?lat=21.0245&lon=105.8412 "
            ),
            "{}",
            heads[0]
        );
        assert_eq!(unreached.told, json!({"error": super::super::UNREACHED}));
        assert_eq!(
            unreached.how,
            "the weather was not fetched: connection timed out; nor from the backup service: connection timed out"
        );
        assert!(unreached_in <= super::super::WITHIN, "{unreached_in:?}");
    }

    /// Open-Meteo's forecast failing as `failing` says, its place found at
    /// once; MET answering Hanoi's week, each URL it is asked kept.
    fn failing_with(failing: Error) -> (Fetch, Arc<Mutex<Vec<String>>>, Fetch) {
        let open_meteo: Fetch = Arc::new(move |url: String, _| {
            let failing = failing.clone();
            Box::pin(async move {
                if url.contains("geocoding-api") {
                    Ok(hanoi_found())
                } else {
                    Err(failing)
                }
            })
        });
        let asked = Arc::new(Mutex::new(Vec::new()));
        let kept = asked.clone();
        let met: Fetch = Arc::new(move |url: String, _| {
            kept.lock().unwrap().push(url);
            Box::pin(async { Ok(met_hanoi(false)) })
        });
        (open_meteo, asked, met)
    }

    /// The backup is asked only when Open-Meteo can't be reached, or
    /// answers with a server error. No client error triggers it.
    #[tokio::test]
    async fn the_backup_is_asked_only_when_open_meteo_is_unreached_or_errs() {
        let unreached_by = |failing: Error| async move {
            let (open_meteo, asked, met) = failing_with(failing);
            let weather =
                Weather::new(None, open_meteo, at_noon()).with_backup(met, hanoi_offset());
            let answered = weather.answer(&json!({"place": "Hanoi"})).await;
            let asked = asked.lock().unwrap().clone();
            (answered, asked)
        };
        for failing in [
            Error::Status(400),
            Error::Status(404),
            Error::Status(429),
            Error::UsageLimit(None),
            Error::Status(499),
            Error::Status(600),
            Error::Protocol("JSON"),
            Error::Transport("request"),
        ] {
            let (answered, asked) = unreached_by(failing.clone()).await;
            assert_eq!(
                answered.told,
                json!({"error": super::super::UNREACHED}),
                "{failing}"
            );
            assert_eq!(
                answered.how,
                format!("the weather was not fetched: {failing}")
            );
            assert!(asked.is_empty(), "{failing}: {asked:?}");
        }
        for failing in [
            Error::Transport(OPENING),
            Error::Timeout(OPENING),
            Error::Transport("address"),
            Error::Timeout("request"),
            Error::Status(500),
            Error::Status(502),
            Error::Status(503),
            Error::Status(599),
        ] {
            {
                let (answered, asked) = unreached_by(failing.clone()).await;
                assert_eq!(
                    answered.told["place"], "Hanoi, Vietnam",
                    "{failing}: {}",
                    answered.told
                );
                assert!(
                    answered
                        .how
                        .starts_with("the forecast came from the backup service")
                );
                assert_eq!(asked.len(), 1, "{failing}");
                assert!(
                    asked[0].ends_with("compact?lat=21.0245&lon=105.8412"),
                    "{asked:?}"
                );
                assert!(!asked[0].contains("Hanoi"), "{asked:?}");
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_primary_leaves_time_for_one_backup() {
        let bounds = Arc::new(Mutex::new(Vec::new()));
        let kept = bounds.clone();
        let open_meteo: Fetch = Arc::new(move |url: String, open_within| {
            kept.lock().unwrap().push(open_within);
            Box::pin(async move {
                if url.contains("geocoding-api") {
                    Ok(hanoi_found())
                } else {
                    Err(Error::Timeout(OPENING))
                }
            })
        });
        let (_, asked, met) = failing_with(Error::Timeout(OPENING));
        let weather = Weather::new(None, open_meteo, at_noon()).with_backup(met, hanoi_offset());
        let answered = weather.answer(&json!({"place": "Hanoi"})).await;
        let forecast_bound = bounds.lock().unwrap()[1];
        let asked = asked.lock().unwrap().len();

        assert_eq!(answered.told["place"], "Hanoi, Vietnam");
        assert_eq!(asked, 1);
        assert_eq!(
            forecast_bound,
            super::super::WITHIN - LEFT_FOR_IT - super::super::FORECAST_ANSWERED_IN
        );
    }

    /// The backup's forecast is kept as Open-Meteo's: a follow-up is
    /// answered from it, with nothing fetched.
    #[tokio::test]
    async fn the_backups_forecast_is_kept_as_open_meteos() {
        let (open_meteo, asked, met) = failing_with(Error::Timeout(OPENING));
        let weather = Weather::new(None, open_meteo, at_noon()).with_backup(met, hanoi_offset());
        weather.answer(&json!({"place": "Hanoi"})).await;
        let tomorrow = weather
            .answer(&json!({"place": "Hanoi", "day": "tomorrow"}))
            .await;
        assert_eq!(tomorrow.how, "from what was kept");
        assert_eq!(
            tomorrow.told["weather"],
            "In Hanoi, Vietnam: Tomorrow, Wednesday, 25 to 31°C, thunderstorms, 5.6 mm of rain."
        );
        assert_eq!(asked.lock().unwrap().len(), 1);
    }
}
