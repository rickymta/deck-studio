use deckstudio_core::dashboard::SavedPlace;
use deckstudio_core::protocol::{WeatherDay, WeatherMessage, WeatherNow, WeatherPlace};
use serde::Deserialize;
use std::time::Duration;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// Language searched next to the one of the UI (see [`search_places`]).
const ALSO_SEARCH_IN: &str = "vi";
const BACKOFF_START_SECS: u64 = 60;
const BACKOFF_MAX_SECS: u64 = 900;

#[derive(thiserror::Error, Debug)]
pub enum WeatherError {
    #[error("http: {0}")]
    Http(String),
    #[error("parse: {0}")]
    Parse(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlaceCandidate {
    pub name: String,
    pub country: String,
    pub admin1: Option<String>,
    pub lat: f64,
    pub lon: f64,
    pub timezone: String,
    pub population: Option<u64>,
}

/// Builds the HTTP client used for every Open-Meteo request. TLS runs on rustls with the
/// pure-Rust `ring` provider (no C toolchain/CMake/NASM needed on Windows), installed here
/// once for the process; an already-installed provider is kept.
pub fn build_client() -> Result<reqwest::Client, WeatherError> {
    // Err means another provider was installed first; that one stays in charge.
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder()
        .user_agent(concat!("DeckStudio/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| WeatherError::Http(e.without_url().to_string()))
}

/// Percent-encodes everything outside the RFC 3986 unreserved set.
fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Reduces a BCP 47 tag such as `vi-VN` to the 2-3 letter language code the geocoder
/// accepts; anything unusable falls back to `en`.
pub fn geocode_language(tag: &str) -> String {
    let primary = tag.split(['-', '_']).next().unwrap_or("");
    if (2..=3).contains(&primary.len()) && primary.chars().all(|c| c.is_ascii_alphabetic()) {
        primary.to_ascii_lowercase()
    } else {
        "en".to_string()
    }
}

/// `language` is passed through [`geocode_language`], so any UI locale string is safe.
pub fn geocode_url(query: &str, language: &str) -> String {
    format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=5&language={}&format=json",
        percent_encode(query),
        geocode_language(language)
    )
}

pub fn forecast_url(p: &SavedPlace) -> String {
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}\
         &current=temperature_2m,weather_code,wind_speed_10m,is_day\
         &daily=weather_code,temperature_2m_max,temperature_2m_min\
         &timezone={}&forecast_days=6&wind_speed_unit=kmh",
        p.lat,
        p.lon,
        percent_encode(&p.timezone)
    )
}

#[derive(Deserialize)]
struct GeocodeResponse {
    #[serde(default)]
    results: Vec<GeocodeResult>,
}

#[derive(Deserialize)]
struct GeocodeResult {
    name: String,
    #[serde(default)]
    country: String,
    admin1: Option<String>,
    latitude: f64,
    longitude: f64,
    timezone: String,
    population: Option<u64>,
}

pub fn parse_geocode(json: &str) -> Result<Vec<PlaceCandidate>, WeatherError> {
    let r: GeocodeResponse =
        serde_json::from_str(json).map_err(|e| WeatherError::Parse(e.to_string()))?;
    Ok(r.results
        .into_iter()
        .map(|g| PlaceCandidate {
            name: g.name,
            country: g.country,
            admin1: g.admin1,
            lat: g.latitude,
            lon: g.longitude,
            timezone: g.timezone,
            population: g.population,
        })
        .collect())
}

/// Joins the matches of two searches for the same text, without repeating a place. The list
/// whose best match has more inhabitants goes first (`a` on a tie); each keeps its own order.
pub fn merge_places(a: Vec<PlaceCandidate>, b: Vec<PlaceCandidate>) -> Vec<PlaceCandidate> {
    let best = |v: &[PlaceCandidate]| v.first().map(|p| p.population.unwrap_or(0));
    let (mut merged, rest) = if best(&b) > best(&a) { (b, a) } else { (a, b) };
    for p in rest {
        if !merged.iter().any(|m| m.lat == p.lat && m.lon == p.lon) {
            merged.push(p);
        }
    }
    merged
}

#[derive(Deserialize)]
struct ForecastResponse {
    current: Current,
    daily: Daily,
}

#[derive(Deserialize)]
struct Current {
    temperature_2m: f32,
    weather_code: u16,
    wind_speed_10m: f32,
    is_day: u8,
}

#[derive(Deserialize)]
struct Daily {
    time: Vec<String>,
    weather_code: Vec<u16>,
    temperature_2m_max: Vec<f32>,
    temperature_2m_min: Vec<f32>,
}

/// Maps an Open-Meteo forecast to a `WeatherMessage`. The first daily entry
/// (today) is dropped and up to the next 5 days are kept; if the response has
/// fewer than 6 days, whatever exists after today is returned.
pub fn parse_forecast(
    json: &str,
    place: &SavedPlace,
    now_ms: u64,
) -> Result<WeatherMessage, WeatherError> {
    let r: ForecastResponse =
        serde_json::from_str(json).map_err(|e| WeatherError::Parse(e.to_string()))?;
    let d = &r.daily;
    let n = d.time.len();
    if d.weather_code.len() != n
        || d.temperature_2m_max.len() != n
        || d.temperature_2m_min.len() != n
    {
        return Err(WeatherError::Parse("daily arrays differ in length".into()));
    }
    let daily = (1..n.min(6))
        .map(|i| WeatherDay {
            date: d.time[i].clone(),
            code: d.weather_code[i],
            max_c: d.temperature_2m_max[i],
            min_c: d.temperature_2m_min[i],
        })
        .collect();
    Ok(WeatherMessage {
        place: WeatherPlace {
            name: place.name.clone(),
            country: place.country.clone(),
        },
        current: WeatherNow {
            temp_c: r.current.temperature_2m,
            code: r.current.weather_code,
            wind_kmh: r.current.wind_speed_10m,
            is_day: r.current.is_day != 0,
        },
        daily,
        updated_at: now_ms,
    })
}

/// Retry delay: errors give 60 s, 120 s, 240 s, … capped at 900 s;
/// success gives the 900 s refresh interval and resets.
#[derive(Debug, Default)]
pub struct Backoff {
    current: u64,
}

impl Backoff {
    pub fn new() -> Self {
        Self { current: 0 }
    }

    pub fn on_error(&mut self) -> Duration {
        self.current = if self.current == 0 {
            BACKOFF_START_SECS
        } else {
            (self.current * 2).min(BACKOFF_MAX_SECS)
        };
        Duration::from_secs(self.current)
    }

    pub fn on_success(&mut self) -> Duration {
        self.current = 0;
        Duration::from_secs(BACKOFF_MAX_SECS)
    }
}

async fn get_text(client: &reqwest::Client, url: &str) -> Result<String, WeatherError> {
    let resp = client
        .get(url)
        .timeout(REQUEST_TIMEOUT)
        .send()
        .await
        .map_err(|e| WeatherError::Http(e.without_url().to_string()))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(WeatherError::Http(format!("status {status}")));
    }
    resp.text()
        .await
        .map_err(|e| WeatherError::Http(e.without_url().to_string()))
}

async fn search_in(
    client: &reqwest::Client,
    query: &str,
    language: &str,
) -> Result<Vec<PlaceCandidate>, WeatherError> {
    parse_geocode(&get_text(client, &geocode_url(query, language)).await?)
}

/// Searches in `language` and also in Vietnamese: the geocoder only knows a place by its names in
/// the language asked for, so "Hà Nội" in English finds a village but not the capital.
/// Fails only when both searches fail.
pub async fn search_places(
    client: &reqwest::Client,
    query: &str,
    language: &str,
) -> Result<Vec<PlaceCandidate>, WeatherError> {
    if geocode_language(language) == ALSO_SEARCH_IN {
        return search_in(client, query, language).await;
    }
    match tokio::join!(
        search_in(client, query, language),
        search_in(client, query, ALSO_SEARCH_IN)
    ) {
        (Ok(a), Ok(b)) => Ok(merge_places(a, b)),
        (Ok(found), Err(_)) | (Err(_), Ok(found)) => Ok(found),
        (Err(e), Err(_)) => Err(e),
    }
}

pub async fn fetch_forecast(
    client: &reqwest::Client,
    p: &SavedPlace,
) -> Result<WeatherMessage, WeatherError> {
    let body = get_text(client, &forecast_url(p)).await?;
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    parse_forecast(&body, p, now_ms)
}
