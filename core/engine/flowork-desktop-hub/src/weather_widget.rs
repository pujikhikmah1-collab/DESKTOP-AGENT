use crate::desktop_scene::{draw_readable_text, draw_text, viewport_transform};
use crate::ffi::*;
use crate::widget_geometry::{polygon_path, Point, QuadLayout};
use serde::Deserialize;
use serde_json::Value;
use std::env;
use std::ffi::c_void;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

const PANEL_WIDTH: f64 = 425.0;
const PANEL_HEIGHT: f64 = 190.0;
const MIN_WIDTH: f64 = 300.0;
const MAX_WIDTH: f64 = 900.0;
const MIN_HEIGHT: f64 = 120.0;
const MAX_HEIGHT: f64 = 500.0;
const UPDATE_INTERVAL: Duration = Duration::from_secs(30 * 60);
const ERROR_RETRY_INTERVAL: Duration = Duration::from_secs(5 * 60);
const REQUEST_TIMEOUT: &str = "15";
const DEFAULT_LOCATION: &str = "Jakarta";
const DEFAULT_LATITUDE: f64 = -6.2088;
const DEFAULT_LONGITUDE: f64 = 106.8456;

const DEFAULT_LAYOUT: QuadLayout = QuadLayout {
    width: PANEL_WIDTH,
    height: PANEL_HEIGHT,
    corners: [
        Point { x: 297.0, y: 820.0 },
        Point { x: 722.0, y: 820.0 },
        Point {
            x: 722.0,
            y: 1010.0,
        },
        Point {
            x: 297.0,
            y: 1010.0,
        },
    ],
};

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
struct WeatherSettings {
    layout: QuadLayout,
    location: String,
    latitude: f64,
    longitude: f64,
}

impl Default for WeatherSettings {
    fn default() -> Self {
        Self {
            layout: DEFAULT_LAYOUT,
            location: DEFAULT_LOCATION.to_owned(),
            latitude: DEFAULT_LATITUDE,
            longitude: DEFAULT_LONGITUDE,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
struct ForecastResponse {
    current: CurrentWeather,
    daily: DailyWeather,
}

#[derive(Clone, Debug, Deserialize)]
struct CurrentWeather {
    temperature_2m: f64,
    relative_humidity_2m: u8,
    apparent_temperature: f64,
    weather_code: u16,
}

#[derive(Clone, Debug, Deserialize)]
struct DailyWeather {
    temperature_2m_max: Vec<f64>,
    temperature_2m_min: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq)]
struct WeatherSnapshot {
    temperature_c: f64,
    apparent_temperature_c: f64,
    humidity_percent: u8,
    weather_code: u16,
    high_c: f64,
    low_c: f64,
}

pub(crate) struct WeatherWidget {
    settings: WeatherSettings,
    receiver: Option<Receiver<Result<WeatherSnapshot, String>>>,
    snapshot: Option<WeatherSnapshot>,
    last_error: Option<String>,
}

impl WeatherWidget {
    pub(crate) fn new() -> Result<Self, String> {
        let config_path = config_path()?;
        let settings = match fs::read(&config_path) {
            Ok(contents) => read_settings(&contents).map_err(|error| {
                format!(
                    "could not parse weather widget settings {}: {error}",
                    config_path.display()
                )
            })?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => WeatherSettings::default(),
            Err(error) => {
                return Err(format!(
                    "could not read weather widget settings {}: {error}",
                    config_path.display()
                ))
            }
        };
        validate_settings(&settings)?;
        let receiver = start_weather_worker(settings.clone())?;
        Ok(Self {
            settings,
            receiver: Some(receiver),
            snapshot: None,
            last_error: None,
        })
    }

    pub(crate) fn fallback() -> Self {
        Self {
            settings: WeatherSettings::default(),
            receiver: None,
            snapshot: None,
            last_error: Some("Weather service is unavailable".to_owned()),
        }
    }

    pub(crate) fn screen_bounds(&self, screen_w: i32, screen_h: i32) -> (f64, f64, f64, f64) {
        screen_bounds(self.settings.layout, screen_w, screen_h)
    }

    pub(crate) unsafe fn draw(&self, cr: *mut c_void, screen_w: i32, screen_h: i32) {
        let layout = self.settings.layout;
        cairo_save(cr);
        viewport_transform(screen_w, screen_h).apply(cr);
        cairo_save(cr);
        polygon_path(cr, layout.corners);
        cairo_clip(cr);
        cairo_transform(cr, &layout.content_transform());

        draw_readable_text(cr, "WEATHER", 14.0, 25.0, 14.0, (0.5, 0.96, 1.0, 1.0), true);
        draw_text(
            cr,
            &self.settings.location.to_uppercase(),
            125.0,
            25.0,
            9.0,
            (0.72, 0.9, 1.0, 0.9),
            true,
        );

        if let Some(snapshot) = &self.snapshot {
            let condition = weather_description(snapshot.weather_code);
            let condition_color = weather_color(snapshot.weather_code);
            draw_readable_text(
                cr,
                &format!("{:.0}°C", snapshot.temperature_c),
                14.0,
                91.0,
                42.0,
                condition_color,
                true,
            );
            draw_text(cr, condition, 155.0, 62.0, 16.0, condition_color, true);
            draw_text(
                cr,
                &format!("Feels like {:.0}°C", snapshot.apparent_temperature_c),
                156.0,
                88.0,
                11.0,
                (0.8, 0.91, 1.0, 0.95),
                true,
            );
            draw_text(
                cr,
                &format!("Humidity  {}%", snapshot.humidity_percent),
                16.0,
                129.0,
                12.0,
                (0.6, 0.88, 1.0, 0.95),
                true,
            );
            draw_text(
                cr,
                &format!(
                    "Today  H {:.0}°  /  L {:.0}°",
                    snapshot.high_c, snapshot.low_c
                ),
                16.0,
                159.0,
                12.0,
                (1.0, 0.76, 0.4, 0.95),
                true,
            );
            if self.last_error.is_some() {
                draw_text(
                    cr,
                    "Update failed; showing last report",
                    16.0,
                    181.0,
                    8.0,
                    (1.0, 0.72, 0.46, 0.95),
                    false,
                );
            }
        } else if let Some(error) = &self.last_error {
            draw_text(
                cr,
                &format!("Weather unavailable: {}", shorten(error, 42)),
                16.0,
                94.0,
                11.0,
                (1.0, 0.52, 0.56, 1.0),
                true,
            );
        } else {
            draw_text(
                cr,
                "Fetching current forecast...",
                16.0,
                94.0,
                12.0,
                (0.78, 0.88, 1.0, 0.9),
                true,
            );
        }

        cairo_restore(cr);
        cairo_restore(cr);
    }

    pub(crate) fn refresh(&mut self) -> (bool, Option<String>) {
        let mut changed = false;
        let mut report_error = None;
        loop {
            let result = match self.receiver.as_ref() {
                Some(receiver) => receiver.try_recv(),
                None => break,
            };
            match result {
                Ok(Ok(snapshot)) => {
                    changed |=
                        self.snapshot.as_ref() != Some(&snapshot) || self.last_error.is_some();
                    self.snapshot = Some(snapshot);
                    self.last_error = None;
                }
                Ok(Err(error)) => {
                    if self.last_error.as_ref() != Some(&error) {
                        changed = true;
                        report_error = Some(error.clone());
                    }
                    self.last_error = Some(error);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.receiver = None;
                    let error = "weather update worker stopped".to_owned();
                    if self.last_error.as_ref() != Some(&error) {
                        changed = true;
                        report_error = Some(error.clone());
                    }
                    self.last_error = Some(error);
                    break;
                }
            }
        }
        (changed, report_error)
    }
}

fn start_weather_worker(
    settings: WeatherSettings,
) -> Result<Receiver<Result<WeatherSnapshot, String>>, String> {
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .name("flowork-weather-updater".to_owned())
        .spawn(move || loop {
            let result = fetch_weather(&settings);
            let delay = if result.is_err() {
                ERROR_RETRY_INTERVAL
            } else {
                UPDATE_INTERVAL
            };
            if sender.send(result).is_err() {
                break;
            }
            thread::sleep(delay);
        })
        .map_err(|error| format!("could not start weather updater: {error}"))?;
    Ok(receiver)
}

fn fetch_weather(settings: &WeatherSettings) -> Result<WeatherSnapshot, String> {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}&current=temperature_2m,relative_humidity_2m,apparent_temperature,weather_code&daily=temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=1",
        settings.latitude, settings.longitude
    );
    let output = Command::new("curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--max-time",
            REQUEST_TIMEOUT,
            &url,
        ])
        .output()
        .map_err(|error| format!("could not start weather request: {error}"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if detail.is_empty() {
            format!("weather request exited with {}", output.status)
        } else {
            format!("weather request failed: {detail}")
        });
    }
    parse_weather(&output.stdout)
}

fn parse_weather(contents: &[u8]) -> Result<WeatherSnapshot, String> {
    let response: ForecastResponse = serde_json::from_slice(contents)
        .map_err(|error| format!("could not parse weather response: {error}"))?;
    let high_c = response
        .daily
        .temperature_2m_max
        .first()
        .copied()
        .ok_or_else(|| "weather response has no daily high".to_owned())?;
    let low_c = response
        .daily
        .temperature_2m_min
        .first()
        .copied()
        .ok_or_else(|| "weather response has no daily low".to_owned())?;
    let values = [
        response.current.temperature_2m,
        response.current.apparent_temperature,
        high_c,
        low_c,
    ];
    if values.iter().any(|value| !value.is_finite()) {
        return Err("weather response contains an invalid temperature".to_owned());
    }
    Ok(WeatherSnapshot {
        temperature_c: response.current.temperature_2m,
        apparent_temperature_c: response.current.apparent_temperature,
        humidity_percent: response.current.relative_humidity_2m,
        weather_code: response.current.weather_code,
        high_c,
        low_c,
    })
}

fn weather_description(code: u16) -> &'static str {
    match code {
        0 => "Clear",
        1 => "Mostly clear",
        2 => "Partly cloudy",
        3 => "Cloudy",
        45 | 48 => "Fog",
        51 | 53 | 55 | 56 | 57 => "Drizzle",
        61 | 63 | 65 | 66 | 67 => "Rain",
        71 | 73 | 75 | 77 | 85 | 86 => "Snow",
        80 | 81 | 82 => "Rain showers",
        95 | 96 | 99 => "Thunderstorm",
        _ => "Conditions unavailable",
    }
}

fn weather_color(code: u16) -> (f64, f64, f64, f64) {
    match code {
        0 | 1 => (1.0, 0.78, 0.35, 1.0),
        51..=67 | 80..=82 => (0.45, 0.78, 1.0, 1.0),
        95..=99 => (1.0, 0.57, 0.48, 1.0),
        _ => (0.63, 0.92, 1.0, 1.0),
    }
}

fn read_settings(contents: &[u8]) -> Result<WeatherSettings, serde_json::Error> {
    let value = serde_json::from_slice::<Value>(contents)?;
    if value.get("layout").is_some() {
        serde_json::from_value(value)
    } else {
        let layout = serde_json::from_value(value)?;
        Ok(WeatherSettings {
            layout,
            ..WeatherSettings::default()
        })
    }
}

fn validate_settings(settings: &WeatherSettings) -> Result<(), String> {
    validate_layout(settings.layout)?;
    if settings.location.trim().is_empty() || settings.location.chars().count() > 40 {
        return Err("weather widget location must contain 1 to 40 characters".to_owned());
    }
    if !settings.latitude.is_finite()
        || !(-90.0..=90.0).contains(&settings.latitude)
        || !settings.longitude.is_finite()
        || !(-180.0..=180.0).contains(&settings.longitude)
    {
        return Err(
            "weather widget coordinates are outside valid latitude/longitude ranges".into(),
        );
    }
    Ok(())
}

fn validate_layout(layout: QuadLayout) -> Result<(), String> {
    layout.validate()?;
    if !(MIN_WIDTH..=MAX_WIDTH).contains(&layout.width)
        || !(MIN_HEIGHT..=MAX_HEIGHT).contains(&layout.height)
    {
        return Err("weather widget layout is outside the supported size".to_owned());
    }
    Ok(())
}

fn config_path() -> Result<PathBuf, String> {
    let config_home = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .ok_or_else(|| "could not determine weather widget settings directory".to_owned())?;
    Ok(config_home.join("flowork").join("weather-widget.json"))
}

fn screen_bounds(layout: QuadLayout, screen_w: i32, screen_h: i32) -> (f64, f64, f64, f64) {
    let transform = viewport_transform(screen_w, screen_h);
    layout.corners.iter().fold(
        (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ),
        |(left, top, right, bottom), corner| {
            let x = transform.offset_x + corner.x * transform.scale;
            let y = transform.offset_y + corner.y * transform.scale;
            (left.min(x), top.min(y), right.max(x), bottom.max(y))
        },
    )
}

fn shorten(value: &str, max_chars: usize) -> String {
    let mut chars = value.chars();
    let shortened = chars.by_ref().take(max_chars).collect::<String>();
    if chars.next().is_some() {
        format!("{shortened}...")
    } else {
        shortened
    }
}

#[cfg(test)]
mod tests {
    use super::{
        parse_weather, read_settings, validate_layout, weather_description, WeatherSettings,
        DEFAULT_LAYOUT,
    };

    #[test]
    fn parses_current_and_daily_forecast_fields() {
        let response = br#"{
            "current": {
                "temperature_2m": 26.0,
                "relative_humidity_2m": 95,
                "apparent_temperature": 32.1,
                "weather_code": 3
            },
            "daily": {
                "temperature_2m_max": [32.2],
                "temperature_2m_min": [25.4]
            }
        }"#;
        let snapshot = parse_weather(response).expect("parse weather response");
        assert_eq!(snapshot.temperature_c, 26.0);
        assert_eq!(snapshot.humidity_percent, 95);
        assert_eq!(snapshot.high_c, 32.2);
        assert_eq!(weather_description(snapshot.weather_code), "Cloudy");
    }

    #[test]
    fn old_layout_settings_keep_default_weather_location() {
        let contents = serde_json::to_vec(&DEFAULT_LAYOUT).expect("serialize old settings");
        let settings = read_settings(&contents).expect("read old settings");
        assert_eq!(settings.layout, DEFAULT_LAYOUT);
        assert_eq!(settings.location, WeatherSettings::default().location);
    }

    #[test]
    fn weather_widget_keeps_its_locked_default_position() {
        assert!(validate_layout(DEFAULT_LAYOUT).is_ok());
        assert_eq!(DEFAULT_LAYOUT.input_rectangle(), (297, 820, 425, 190));
        assert_eq!(WeatherSettings::default().layout, DEFAULT_LAYOUT);
    }
}
