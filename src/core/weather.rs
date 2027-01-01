//! Cuaca dan pencarian kota dari open-meteo.com. Yang dikirim hanya koordinat kota atau nama yang dicari.
use crate::{
    clock::{DAY, days},
    settings::Place,
    win::http,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Sky {
    Clear,
    Partly,
    Cloudy,
    Fog,
    Drizzle,
    Rain,
    Snow,
    Storm,
}

impl Sky {
    /// Kode cuaca WMO.
    fn of(code: i64) -> Sky {
        match code {
            0 | 1 => Sky::Clear,
            2 => Sky::Partly,
            45 | 48 => Sky::Fog,
            51..=57 => Sky::Drizzle,
            71..=77 | 85 | 86 => Sky::Snow,
            95.. => Sky::Storm,
            60..=82 => Sky::Rain,
            _ => Sky::Cloudy,
        }
    }
    /// Seperti `name`, dengan sebutan untuk malam hari.
    pub fn describe(self, day: bool) -> &'static str {
        if self == Sky::Clear && !day { "Langit cerah" } else { self.name() }
    }
    pub fn name(self) -> &'static str {
        match self {
            Sky::Clear => "Cerah",
            Sky::Partly => "Cerah berawan",
            Sky::Cloudy => "Berawan",
            Sky::Fog => "Berkabut",
            Sky::Drizzle => "Gerimis",
            Sky::Rain => "Hujan",
            Sky::Snow => "Salju",
            Sky::Storm => "Hujan petir",
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Hour {
    /// Jam setempat di kotanya, detik sejak 1970.
    pub at: i64,
    pub temp: f64,
    pub sky: Sky,
    pub day: bool,
    pub rain: i64,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Daily {
    pub at: i64,
    pub most: f64,
    pub least: f64,
    pub sky: Sky,
    pub rain: i64,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Report {
    /// Kapan diambil, detik UTC.
    pub at: i64,
    pub offset: i64,
    pub temp: f64,
    pub feels: f64,
    pub humidity: i64,
    pub wind: f64,
    pub sky: Sky,
    pub day: bool,
    pub hours: Vec<Hour>,
    pub days: Vec<Daily>,
}

#[derive(Deserialize)]
struct Raw {
    utc_offset_seconds: i64,
    current: Now,
    hourly: Hours,
    daily: Days,
}
#[derive(Deserialize)]
struct Now {
    temperature_2m: f64,
    apparent_temperature: f64,
    relative_humidity_2m: f64,
    weather_code: f64,
    wind_speed_10m: f64,
    is_day: f64,
}
#[derive(Deserialize)]
struct Hours {
    time: Vec<String>,
    temperature_2m: Vec<Option<f64>>,
    weather_code: Vec<Option<f64>>,
    #[serde(default)]
    precipitation_probability: Vec<Option<f64>>,
    is_day: Vec<Option<f64>>,
}
#[derive(Deserialize)]
struct Days {
    time: Vec<String>,
    weather_code: Vec<Option<f64>>,
    temperature_2m_max: Vec<Option<f64>>,
    temperature_2m_min: Vec<Option<f64>>,
    #[serde(default)]
    precipitation_probability_max: Vec<Option<f64>>,
}

/// "2026-12-23T23:45" atau "2026-12-23".
fn time(s: &str) -> Option<i64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let d = days(n(0, 4)?, n(5, 7)?, n(8, 10)?) * DAY;
    Some(if s.len() >= 16 { d + n(11, 13)? * 3600 + n(14, 16)? * 60 } else { d })
}

pub fn read(json: &[u8], now: i64) -> Option<Report> {
    let r: Raw = serde_json::from_slice(json).ok()?;
    let at = |v: &[Option<f64>], i: usize| v.get(i).copied().flatten().unwrap_or(0.0);
    let (h, d, c) = (&r.hourly, &r.daily, &r.current);
    let local = now + r.utc_offset_seconds;
    Some(Report {
        at: now,
        offset: r.utc_offset_seconds,
        temp: c.temperature_2m,
        feels: c.apparent_temperature,
        humidity: c.relative_humidity_2m.round() as i64,
        wind: c.wind_speed_10m,
        sky: Sky::of(c.weather_code as i64),
        day: c.is_day == 1.0,
        // Cukup dua hari ke depan; sisanya tidak pernah ditampilkan.
        hours: h
            .time
            .iter()
            .enumerate()
            .filter_map(|(i, t)| {
                let t = time(t).filter(|t| (local - 3600..local + 2 * DAY).contains(t))?;
                Some(Hour { at: t, temp: at(&h.temperature_2m, i), sky: Sky::of(at(&h.weather_code, i) as i64), day: at(&h.is_day, i) == 1.0, rain: at(&h.precipitation_probability, i) as i64 })
            })
            .collect(),
        days: d
            .time
            .iter()
            .enumerate()
            .filter_map(|(i, t)| {
                Some(Daily { at: time(t)?, most: at(&d.temperature_2m_max, i), least: at(&d.temperature_2m_min, i), sky: Sky::of(at(&d.weather_code, i) as i64), rain: at(&d.precipitation_probability_max, i) as i64 })
            })
            .collect(),
    })
}

/// Dijalankan di thread latar.
pub fn fetch(p: &Place, now: i64) -> Option<Report> {
    let path = format!(
        "/v1/forecast?latitude={:.3}&longitude={:.3}&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m,is_day\
         &hourly=temperature_2m,weather_code,precipitation_probability,is_day\
         &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max&timezone=auto&forecast_days=7",
        p.lat, p.lon
    );
    match http::get("api.open-meteo.com", &path) {
        Ok((200, body)) => read(&body, now),
        _ => None,
    }
}

#[derive(Deserialize)]
struct Cities {
    #[serde(default)]
    results: Vec<City>,
}
#[derive(Deserialize)]
struct City {
    name: String,
    latitude: f64,
    longitude: f64,
    elevation: Option<f64>,
    timezone: Option<String>,
    country: Option<String>,
    admin1: Option<String>,
}

/// None bila jaringannya bermasalah.
pub fn cities(name: &str, language: &str) -> Option<Vec<Place>> {
    let (status, body) = http::get("geocoding-api.open-meteo.com", &format!("/v1/search?name={}&count=8&language={language}", http::escape(name.trim()))).ok()?;
    if status != 200 {
        return None;
    }
    let found: Cities = serde_json::from_slice(&body).ok()?;
    Some(
        found
            .results
            .into_iter()
            .map(|c| {
                let region = [c.admin1, c.country].into_iter().flatten().filter(|r| !r.is_empty() && *r != c.name).collect::<Vec<_>>().join(", ");
                Place { name: c.name, lat: c.latitude, lon: c.longitude, zone: c.timezone.unwrap_or_default(), elevation: c.elevation.unwrap_or(0.0), region }
            })
            .collect(),
    )
}

pub fn degrees(celsius: f64, fahrenheit: bool) -> String {
    let t = if fahrenheit { celsius * 9.0 / 5.0 + 32.0 } else { celsius };
    // Tanpa penambahan nol, -0,3 tertulis "-0°".
    format!("{:.0}°", t.round() + 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn membaca_prakiraan() {
        // 23 Desember 2026 23.45 WIB.
        let now = days(2026, 12, 23) * DAY + 23 * 3600 + 45 * 60 - 7 * 3600;
        let r = read(include_bytes!("../../tests/data/cuaca.json"), now).unwrap();
        assert_eq!((r.offset, r.temp, r.humidity, r.sky, r.day), (25_200, 25.7, 91, Sky::Partly, false));
        assert_eq!(r.hours[0].at, days(2026, 12, 23) * DAY + 23 * 3600, "mulai jam yang sedang berjalan");
        assert!(!r.days.is_empty() && r.days[0].most >= r.days[0].least);
        assert_eq!((degrees(-0.3, false), degrees(30.0, true)), ("0°".into(), "86°".into()));
        assert!(read(b"{}", now).is_none());
    }

    #[test]
    fn kode_cuaca() {
        assert_eq!([0, 3, 48, 53, 63, 81, 86, 96].map(Sky::of), [Sky::Clear, Sky::Cloudy, Sky::Fog, Sky::Drizzle, Sky::Rain, Sky::Rain, Sky::Snow, Sky::Storm]);
    }
}

/// Menghubungi layanan sungguhan; jalankan dengan `cargo test -- --ignored`.
#[cfg(test)]
mod online {
    use super::*;

    #[test]
    #[ignore = "butuh internet"]
    fn kota_dan_cuaca() {
        let found = cities("Yogyakarta", "id").expect("pencarian kota");
        let city = found.iter().find(|p| p.name.ends_with("Yogyakarta")).expect("Yogyakarta ada di hasilnya");
        assert_eq!(city.zone, "Asia/Jakarta");
        assert!((city.lat + 7.8).abs() < 0.2);
        let now = crate::clock::unix_ms() / 1000;
        let r = fetch(city, now).expect("cuaca");
        assert_eq!(r.offset, 25_200);
        assert!(r.hours.len() >= 24 && r.days.len() == 7 && (10.0..45.0).contains(&r.temp));
    }
}
