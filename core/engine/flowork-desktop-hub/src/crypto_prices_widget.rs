use crate::desktop_scene::{draw_centered_text, draw_readable_text, draw_text, viewport_transform};
use crate::ffi::*;
use crate::widget_geometry::{polygon_path, Point, QuadLayout};
use serde::Deserialize;
use std::env;
use std::ffi::c_void;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const PANEL_WIDTH: f64 = 293.0;
const PANEL_HEIGHT: f64 = 167.0;
const ROW_START: f64 = 42.0;
const ROW_HEIGHT: f64 = 20.0;
const CACHE_RELATIVE_PATH: &str = "flowork/crypto-prices.json";
const LAYOUT_RELATIVE_PATH: &str = "flowork/crypto-prices-widget.json";
const SCRAPER_SOURCE: &str = include_str!("../scripts/crypto_prices_update.py");

const DEFAULT_LAYOUT: QuadLayout = QuadLayout {
    width: PANEL_WIDTH,
    height: PANEL_HEIGHT,
    corners: [
        Point {
            x: 1724.0,
            y: 550.0,
        },
        Point {
            x: 2017.0,
            y: 550.0,
        },
        Point {
            x: 2017.0,
            y: 717.0,
        },
        Point {
            x: 1724.0,
            y: 717.0,
        },
    ],
};

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
struct CryptoCache {
    attempted_at_epoch: Option<i64>,
    next_update_epoch: Option<i64>,
    updated_at: Option<String>,
    last_error: Option<String>,
    coins: Vec<CryptoCoin>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
struct CryptoCoin {
    id: String,
    symbol: String,
    name: String,
    market_cap: u64,
    market_cap_rank: u32,
    current_price: f64,
    change_24h: Option<f64>,
}

pub(crate) struct CryptoPricesWidget {
    layout: QuadLayout,
    cache_path: PathBuf,
    cache: CryptoCache,
    cache_contents: Option<Vec<u8>>,
    last_read_error: Option<String>,
}

impl CryptoPricesWidget {
    pub(crate) fn new() -> Result<Self, String> {
        let cache_path = cache_path()?;
        let config_path = layout_config_path()?;
        let layout = match fs::read(&config_path) {
            Ok(contents) => serde_json::from_slice::<QuadLayout>(&contents).map_err(|error| {
                format!(
                    "could not parse crypto prices widget settings {}: {error}",
                    config_path.display()
                )
            })?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => DEFAULT_LAYOUT,
            Err(error) => {
                return Err(format!(
                    "could not read crypto prices widget settings {}: {error}",
                    config_path.display()
                ))
            }
        };
        validate_layout(layout)?;
        let (cache, cache_contents, last_read_error) = match read_cache(&cache_path) {
            Ok(Some((cache, contents))) => (cache, Some(contents), None),
            Ok(None) => (CryptoCache::default(), None, None),
            Err(error) => {
                eprintln!("Crypto prices widget: {error}");
                (CryptoCache::default(), None, Some(error))
            }
        };
        let widget = Self {
            layout,
            cache_path,
            cache,
            cache_contents,
            last_read_error,
        };
        widget.start_hourly_updater()?;
        Ok(widget)
    }

    pub(crate) fn fallback() -> Self {
        let cache_path = cache_path().unwrap_or_else(|_| {
            PathBuf::from("/home/mrflow/.local/share").join(CACHE_RELATIVE_PATH)
        });
        Self {
            layout: DEFAULT_LAYOUT,
            cache_path,
            cache: CryptoCache::default(),
            cache_contents: None,
            last_read_error: None,
        }
    }

    fn start_hourly_updater(&self) -> Result<(), String> {
        let output_path = self.cache_path.clone();
        thread::Builder::new()
            .name("crypto-prices-updater".to_owned())
            .spawn(move || loop {
                match Command::new("python3")
                    .arg("-c")
                    .arg(SCRAPER_SOURCE)
                    .env("FLOWORK_CRYPTO_PRICES_OUTPUT", &output_path)
                    .status()
                {
                    Ok(status) if status.success() => {}
                    Ok(status) => {
                        eprintln!("Crypto price updater exited with status {status}");
                    }
                    Err(error) => {
                        eprintln!("Could not run crypto price updater: {error}");
                    }
                }
                thread::sleep(Duration::from_secs(60));
            })
            .map_err(|error| format!("could not start crypto price updater: {error}"))?;
        Ok(())
    }

    pub(crate) unsafe fn draw(&self, cr: *mut c_void, screen_w: i32, screen_h: i32) {
        cairo_save(cr);
        viewport_transform(screen_w, screen_h).apply(cr);
        cairo_save(cr);
        polygon_path(cr, self.layout.corners);
        cairo_clip(cr);
        cairo_transform(cr, &self.layout.content_transform());

        draw_readable_text(
            cr,
            "TOP 5 CRYPTO / USD",
            13.0,
            17.0,
            13.0,
            (0.5, 0.96, 1.0, 1.0),
            true,
        );
        draw_text(
            cr,
            "MARKET CAP RANKED · 24H CHANGE",
            13.0,
            29.0,
            7.5,
            (0.84, 0.98, 1.0, 1.0),
            true,
        );
        draw_centered_text(cr, "USD", 177.0, 39.0, 7.5, (0.83, 0.94, 1.0, 0.95), true);
        draw_centered_text(cr, "24H", 248.0, 39.0, 7.5, (0.83, 0.94, 1.0, 0.95), true);

        if self.cache.coins.is_empty() {
            let message = if self.cache.last_error.is_some() {
                "NO SNAPSHOT · API UPDATE FAILED"
            } else {
                "WAITING FOR MARKET DATA..."
            };
            draw_text(cr, message, 14.0, 83.0, 9.0, (1.0, 1.0, 1.0, 1.0), false);
        } else {
            for (index, coin) in self.cache.coins.iter().take(5).enumerate() {
                let row_top = ROW_START + index as f64 * ROW_HEIGHT;
                draw_text(
                    cr,
                    &format!("{:02}", coin.market_cap_rank),
                    12.0,
                    row_top + 10.0,
                    8.5,
                    (0.58, 0.98, 1.0, 1.0),
                    true,
                );
                draw_readable_text(
                    cr,
                    &truncate(&format!("{} {}", coin.symbol, coin.name), 15),
                    34.0,
                    row_top + 10.0,
                    9.0,
                    (1.0, 1.0, 1.0, 1.0),
                    true,
                );
                draw_centered_text(
                    cr,
                    &format_price(coin.current_price),
                    177.0,
                    row_top + 10.0,
                    9.5,
                    (0.96, 0.99, 1.0, 1.0),
                    true,
                );
                let (change, color) = match coin.change_24h {
                    Some(value) if value > 0.0 => (format!("{value:+.2}%"), (0.43, 1.0, 0.64, 1.0)),
                    Some(value) if value < 0.0 => (format!("{value:+.2}%"), (1.0, 0.47, 0.52, 1.0)),
                    Some(value) => (format!("{value:+.2}%"), (0.94, 0.97, 1.0, 1.0)),
                    None => ("N/A".to_owned(), (0.78, 0.86, 0.94, 0.95)),
                };
                draw_centered_text(cr, &change, 248.0, row_top + 10.0, 8.5, color, true);
            }
        }

        let countdown = countdown_text(&self.cache, unix_now());
        let footer = if self.cache.last_error.is_some() {
            format!("RETRY IN {countdown}")
        } else if self.cache.next_update_epoch.is_some() {
            format!("NEXT UPDATE {countdown}")
        } else {
            countdown
        };
        draw_text(
            cr,
            &footer,
            13.0,
            PANEL_HEIGHT - 8.0,
            8.0,
            (0.88, 0.97, 1.0, 1.0),
            false,
        );

        cairo_restore(cr);
        cairo_restore(cr);
    }

    pub(crate) fn refresh(&mut self) -> (bool, Option<String>) {
        match read_cache(&self.cache_path) {
            Ok(Some((cache, contents))) => {
                let changed = self.cache_contents.as_ref() != Some(&contents);
                self.cache = cache;
                self.cache_contents = Some(contents);
                self.last_read_error = None;
                (changed, None)
            }
            Ok(None) => (false, None),
            Err(error) => {
                if self.last_read_error.as_ref() == Some(&error) {
                    (false, None)
                } else {
                    self.last_read_error = Some(error.clone());
                    (false, Some(error))
                }
            }
        }
    }
}

fn cache_path() -> Result<PathBuf, String> {
    let data_home = match env::var_os("XDG_DATA_HOME") {
        Some(path) => PathBuf::from(path),
        None => PathBuf::from(env::var_os("HOME").ok_or_else(|| "HOME is not set".to_owned())?)
            .join(".local/share"),
    };
    Ok(data_home.join(CACHE_RELATIVE_PATH))
}

fn layout_config_path() -> Result<PathBuf, String> {
    let config_home = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .ok_or_else(|| "could not determine crypto prices widget settings directory".to_owned())?;
    Ok(config_home.join(LAYOUT_RELATIVE_PATH))
}

fn validate_layout(layout: QuadLayout) -> Result<(), String> {
    layout.validate()?;
    if !(240.0..=900.0).contains(&layout.width) || !(130.0..=400.0).contains(&layout.height) {
        return Err("crypto prices widget layout is outside the supported size".to_owned());
    }
    Ok(())
}

fn read_cache(path: &Path) -> Result<Option<(CryptoCache, Vec<u8>)>, String> {
    let contents = match fs::read(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("could not read {}: {error}", path.display())),
    };
    let cache: CryptoCache = serde_json::from_slice(&contents)
        .map_err(|error| format!("could not parse {}: {error}", path.display()))?;
    if cache.coins.len() > 5
        || cache.coins.iter().any(|coin| {
            coin.id.is_empty()
                || coin.symbol.is_empty()
                || coin.name.is_empty()
                || coin.market_cap == 0
                || !coin.current_price.is_finite()
                || coin.current_price <= 0.0
                || coin.change_24h.is_some_and(|change| !change.is_finite())
        })
    {
        return Err(format!(
            "crypto price cache contains invalid market data: {}",
            path.display()
        ));
    }
    Ok(Some((cache, contents)))
}

fn countdown_text(cache: &CryptoCache, now: Option<i64>) -> String {
    let Some(next_update) = cache.next_update_epoch else {
        return "WAITING FOR FIRST SNAPSHOT".to_owned();
    };
    let Some(now) = now else {
        return "UPDATE TIMER UNAVAILABLE".to_owned();
    };
    let seconds = next_update.saturating_sub(now);
    if seconds <= 0 {
        return "UPDATING...".to_owned();
    }
    let seconds = seconds as u64;
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        (seconds % 3600) / 60,
        seconds % 60
    )
}

fn unix_now() -> Option<i64> {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    i64::try_from(seconds).ok()
}

fn format_price(price: f64) -> String {
    if !price.is_finite() || price <= 0.0 {
        return "N/A".to_owned();
    }
    let decimals = if price >= 10_000.0 {
        0
    } else if price >= 1.0 {
        2
    } else if price >= 0.01 {
        4
    } else {
        6
    };
    let formatted = format!("{price:.decimals$}");
    let (integer, fraction) = formatted
        .split_once('.')
        .map(|(integer, fraction)| (integer, Some(fraction)))
        .unwrap_or((&formatted, None));
    let mut grouped = String::with_capacity(formatted.len() + formatted.len() / 3);
    for (index, character) in integer.chars().enumerate() {
        if index > 0 && (integer.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(character);
    }
    if let Some(fraction) = fraction {
        grouped.push('.');
        grouped.push_str(fraction);
    }
    format!("${grouped}")
}

fn truncate(value: &str, max_chars: usize) -> String {
    let mut chars = value.chars();
    let prefix = chars.by_ref().take(max_chars).collect::<String>();
    if chars.next().is_some() {
        format!("{prefix}...")
    } else {
        prefix
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_widget() -> CryptoPricesWidget {
        CryptoPricesWidget {
            layout: DEFAULT_LAYOUT,
            cache_path: PathBuf::new(),
            cache: CryptoCache::default(),
            cache_contents: None,
            last_read_error: None,
        }
    }

    #[test]
    fn locked_panel_stays_below_trending() {
        let widget = test_widget();
        assert!(validate_layout(DEFAULT_LAYOUT).is_ok());
        assert_eq!(widget.layout.input_rectangle(), (1724, 550, 293, 167));
        assert_eq!(widget.layout.corners[0].y, 550.0);
        assert_eq!(widget.layout.corners[2].y, 717.0);
    }

    #[test]
    fn formats_prices_with_useful_precision() {
        assert_eq!(format_price(46_799.0), "$46,799");
        assert_eq!(format_price(1_446.31), "$1,446.31");
        assert_eq!(format_price(0.999357), "$0.9994");
    }

    #[test]
    fn reads_market_snapshot_json() {
        let cache: CryptoCache = serde_json::from_str(
            r#"{
                "attempted_at_epoch": 100,
                "next_update_epoch": 3700,
                "updated_at": "2026-12-11T19:00:00+00:00",
                "last_error": null,
                "coins": [{
                    "id": "bitcoin",
                    "symbol": "BTC",
                    "name": "Bitcoin",
                    "market_cap": 1000000,
                    "market_cap_rank": 1,
                    "current_price": 90000.25,
                    "change_24h": -1.5
                }]
            }"#,
        )
        .unwrap();

        assert_eq!(cache.coins.len(), 1);
        assert_eq!(cache.coins[0].symbol, "BTC");
        assert_eq!(cache.coins[0].change_24h, Some(-1.5));
        assert_eq!(countdown_text(&cache, Some(100)), "01:00:00");
    }

    #[test]
    fn countdown_shows_remaining_time_or_pending_state() {
        let cache = CryptoCache {
            next_update_epoch: Some(3661),
            ..CryptoCache::default()
        };
        assert_eq!(countdown_text(&cache, Some(1)), "01:01:00");
        assert_eq!(countdown_text(&cache, Some(3661)), "UPDATING...");
        assert_eq!(
            countdown_text(&CryptoCache::default(), Some(1)),
            "WAITING FOR FIRST SNAPSHOT"
        );
    }
}
