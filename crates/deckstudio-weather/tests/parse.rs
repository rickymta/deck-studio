use deckstudio_core::dashboard::SavedPlace;
use deckstudio_weather::{
    Backoff, PlaceCandidate, build_client, forecast_url, geocode_url, merge_places, parse_forecast,
    parse_geocode,
};
use std::time::Duration;

const FORECAST: &str = include_str!("fixtures/forecast.json");
const GEOCODE: &str = include_str!("fixtures/geocode.json");

fn place() -> SavedPlace {
    SavedPlace {
        name: "Hà Nội".into(),
        country: "Vietnam".into(),
        lat: 21.0245,
        lon: 105.84117,
        timezone: "Asia/Ho_Chi_Minh".into(),
    }
}

#[test]
fn parse_forecast_maps_current_and_five_days() {
    let m = parse_forecast(FORECAST, &place(), 1234).unwrap();
    assert_eq!(m.place.name, "Hà Nội");
    assert_eq!(m.place.country, "Vietnam");
    assert_eq!(m.updated_at, 1234);
    assert_eq!(m.current.temp_c, 24.6);
    assert_eq!(m.current.code, 3);
    assert_eq!(m.current.wind_kmh, 11.4);
    assert!(m.current.is_day);
    assert_eq!(m.daily.len(), 5);
    assert_eq!(m.daily[0].date, "2026-12-22");
    assert_eq!(m.daily[0].code, 61);
    assert_eq!(m.daily[0].max_c, 23.0);
    assert_eq!(m.daily[0].min_c, 17.2);
    assert_eq!(m.daily[4].date, "2026-12-26");
}

#[test]
fn parse_forecast_with_fewer_days_takes_what_exists() {
    let short = r#"{"current":{"temperature_2m":1.0,"weather_code":0,"wind_speed_10m":2.0,"is_day":0},
      "daily":{"time":["2026-12-21","2026-12-22"],"weather_code":[1,2],"temperature_2m_max":[3.0,4.0],"temperature_2m_min":[0.0,1.0]}}"#;
    let m = parse_forecast(short, &place(), 0).unwrap();
    assert!(!m.current.is_day);
    assert_eq!(m.daily.len(), 1);
    assert_eq!(m.daily[0].date, "2026-12-22");
}

#[test]
fn parse_geocode_maps_results() {
    let r = parse_geocode(GEOCODE).unwrap();
    assert_eq!(r.len(), 2);
    assert_eq!(r[0].name, "Hà Nội");
    assert_eq!(r[0].country, "Vietnam");
    assert_eq!(r[0].admin1.as_deref(), Some("Hà Nội"));
    assert_eq!(r[0].timezone, "Asia/Bangkok");
    assert_eq!(r[1].admin1, None);
}

fn candidate(name: &str, lat: f64, population: Option<u64>) -> PlaceCandidate {
    PlaceCandidate {
        name: name.into(),
        country: "Vietnam".into(),
        admin1: None,
        lat,
        lon: 106.0,
        timezone: "Asia/Bangkok".into(),
        population,
    }
}

#[test]
fn merge_places_puts_the_larger_best_match_first_without_repeats() {
    // What Open-Meteo returns for "Hà Nội" in English and in Vietnamese.
    let village = candidate("Hà Nội", 20.47, None);
    let capital = candidate("Hà Nội", 21.02, Some(8_053_663));
    assert_eq!(
        merge_places(
            vec![village.clone()],
            vec![capital.clone(), village.clone()]
        ),
        [capital, village]
    );
}

#[test]
fn merge_places_keeps_the_ui_language_on_a_tie_and_when_the_other_is_empty() {
    let en = candidate("Da Nang", 16.07, Some(988_561));
    let vi = candidate("Đà Nẵng", 16.07, Some(988_561));
    assert_eq!(merge_places(vec![en.clone()], vec![vi.clone()]), [en]);
    let only_vi = vec![vi];
    assert_eq!(merge_places(vec![], only_vi.clone()), only_vi);
    assert_eq!(merge_places(only_vi.clone(), vec![]), only_vi);
    assert!(merge_places(vec![], vec![]).is_empty());
}

#[test]
fn parse_geocode_empty_results() {
    assert!(parse_geocode("{}").unwrap().is_empty());
    assert!(parse_geocode(r#"{"results":[]}"#).unwrap().is_empty());
}

#[test]
fn bad_json_is_error_not_panic() {
    assert!(parse_forecast("not json", &place(), 0).is_err());
    assert!(parse_forecast("{}", &place(), 0).is_err());
    assert!(parse_forecast(r#"{"current":{"temperature_2m":1.0}}"#, &place(), 0).is_err());
    let mismatched = r#"{"current":{"temperature_2m":1.0,"weather_code":0,"wind_speed_10m":2.0,"is_day":1},
      "daily":{"time":["a","b"],"weather_code":[1],"temperature_2m_max":[3.0],"temperature_2m_min":[0.0]}}"#;
    assert!(parse_forecast(mismatched, &place(), 0).is_err());
    let null_in_arrays = r#"{"current":{"temperature_2m":1.0,"weather_code":0,"wind_speed_10m":2.0,"is_day":1},
      "daily":{"time":["a",null],"weather_code":[1,null],"temperature_2m_max":[3.0,null],"temperature_2m_min":[0.0,null]}}"#;
    assert!(parse_forecast(null_in_arrays, &place(), 0).is_err());
    let null_time = r#"{"current":{"temperature_2m":1.0,"weather_code":0,"wind_speed_10m":2.0,"is_day":1},
      "daily":{"time":[null],"weather_code":[1],"temperature_2m_max":[3.0],"temperature_2m_min":[0.0]}}"#;
    assert!(parse_forecast(null_time, &place(), 0).is_err());
    let null_current = r#"{"current":{"temperature_2m":null,"weather_code":0,"wind_speed_10m":2.0,"is_day":1},
      "daily":{"time":["a"],"weather_code":[1],"temperature_2m_max":[3.0],"temperature_2m_min":[0.0]}}"#;
    assert!(parse_forecast(null_current, &place(), 0).is_err());
    assert!(parse_geocode(r#"{"results":[null]}"#).is_err());
    assert!(parse_geocode("not json").is_err());
    assert!(parse_geocode(r#"{"results":[{"name":"x"}]}"#).is_err());
}

#[test]
fn backoff_doubles_to_15_min() {
    let mut b = Backoff::new();
    let secs: Vec<u64> = (0..6).map(|_| b.on_error().as_secs()).collect();
    assert_eq!(secs, [60, 120, 240, 480, 900, 900]);
    assert_eq!(b.on_success(), Duration::from_secs(900));
    assert_eq!(b.on_error(), Duration::from_secs(60));
}

#[test]
fn geocode_language_is_the_primary_subtag_or_english() {
    use deckstudio_weather::geocode_language;
    assert_eq!(geocode_language("vi-VN"), "vi");
    assert_eq!(geocode_language("EN_us"), "en");
    assert_eq!(geocode_language("fr"), "fr");
    for bad in ["", "x", "12", "english-long", "v&i", "../"] {
        assert_eq!(geocode_language(bad), "en", "{bad}");
    }
}

#[test]
fn urls_encode_query_and_timezone() {
    let g = geocode_url("Hà Nội", "vi");
    assert_eq!(
        g,
        "https://geocoding-api.open-meteo.com/v1/search?name=H%C3%A0%20N%E1%BB%99i&count=5&language=vi&format=json"
    );
    assert!(geocode_url("Paris", "fr").contains("&language=fr&"));
    let f = forecast_url(&place());
    assert!(f.starts_with(
        "https://api.open-meteo.com/v1/forecast?latitude=21.0245&longitude=105.84117&"
    ));
    assert!(f.contains("timezone=Asia%2FHo_Chi_Minh"));
    assert!(f.contains("current=temperature_2m,weather_code,wind_speed_10m,is_day"));
    assert!(f.contains("daily=weather_code,temperature_2m_max,temperature_2m_min"));
    assert!(f.ends_with("forecast_days=6&wind_speed_unit=kmh"));
}

#[tokio::test]
#[ignore = "calls the live Open-Meteo API"]
async fn live_search_hanoi() {
    let client = build_client().unwrap();
    let r = deckstudio_weather::search_places(&client, "Hanoi", "en")
        .await
        .unwrap();
    assert!(!r.is_empty());
    println!("{r:?}");
}

#[tokio::test]
#[ignore = "calls the live Open-Meteo API"]
async fn live_search_finds_vietnamese_names_on_an_english_system() {
    let client = build_client().unwrap();
    for (query, lat) in [("Hà Nội", 21.0), ("Ha Noi", 21.0), ("Hồ Chí Minh", 10.8)] {
        let r = deckstudio_weather::search_places(&client, query, "en-US")
            .await
            .unwrap();
        assert!((r[0].lat - lat).abs() < 0.2, "{query}: {r:?}");
    }
}

#[tokio::test]
async fn client_builds_with_ring_provider() {
    assert!(build_client().is_ok());
    assert!(build_client().is_ok());
}
