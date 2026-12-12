use crate::desktop_scene::{draw_centered_text, draw_readable_text, draw_text, viewport_transform};
use crate::ffi::*;
use crate::widget_geometry::{point_in_polygon, polygon_path, Point, QuadLayout};
use serde::Deserialize;
use std::env;
use std::ffi::c_void;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

const PANEL_WIDTH: f64 = 293.0;
const PANEL_HEIGHT: f64 = 181.0;
const ROW_START: f64 = 42.0;
const ROW_HEIGHT: f64 = 38.0;
const CACHE_RELATIVE_PATH: &str = "flowork/github-trending.json";
const LAYOUT_RELATIVE_PATH: &str = "flowork/github-trending-widget.json";
const SCRAPER_SOURCE: &str = include_str!("../scripts/github_trending_update.py");

const DEFAULT_LAYOUT: QuadLayout = QuadLayout {
    width: PANEL_WIDTH,
    height: PANEL_HEIGHT,
    corners: [
        Point {
            x: 1723.0,
            y: 379.0,
        },
        Point {
            x: 2016.0,
            y: 379.0,
        },
        Point {
            x: 2016.0,
            y: 560.0,
        },
        Point {
            x: 1723.0,
            y: 560.0,
        },
    ],
};

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
struct TrendingCache {
    attempted_on: Option<String>,
    updated_at: Option<String>,
    last_error: Option<String>,
    repositories: Vec<TrendingRepository>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
struct TrendingRepository {
    full_name: String,
    description: String,
    language: String,
    stars_today: u64,
}

pub(crate) struct GithubTrendingWidget {
    layout: QuadLayout,
    cache_path: PathBuf,
    cache: TrendingCache,
    cache_contents: Option<Vec<u8>>,
    last_read_error: Option<String>,
    hovered: Option<usize>,
}

impl GithubTrendingWidget {
    pub(crate) fn new() -> Result<Self, String> {
        let cache_path = cache_path()?;
        let config_path = layout_config_path()?;
        let layout = match fs::read(&config_path) {
            Ok(contents) => serde_json::from_slice::<QuadLayout>(&contents).map_err(|error| {
                format!(
                    "could not parse GitHub Trending widget settings {}: {error}",
                    config_path.display()
                )
            })?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => DEFAULT_LAYOUT,
            Err(error) => {
                return Err(format!(
                    "could not read GitHub Trending widget settings {}: {error}",
                    config_path.display()
                ))
            }
        };
        validate_layout(layout)?;
        let (cache, cache_contents, last_read_error) = match read_cache(&cache_path) {
            Ok(Some((cache, contents))) => (cache, Some(contents), None),
            Ok(None) => (TrendingCache::default(), None, None),
            Err(error) => {
                eprintln!("GitHub Trending widget: {error}");
                (TrendingCache::default(), None, Some(error))
            }
        };
        let widget = Self {
            layout,
            cache_path,
            cache,
            cache_contents,
            last_read_error,
            hovered: None,
        };
        widget.start_daily_updater()?;
        Ok(widget)
    }

    pub(crate) fn fallback() -> Self {
        let cache_path = cache_path().unwrap_or_else(|_| {
            PathBuf::from("/home/mrflow/.local/share").join(CACHE_RELATIVE_PATH)
        });
        Self {
            layout: DEFAULT_LAYOUT,
            cache_path,
            cache: TrendingCache::default(),
            cache_contents: None,
            last_read_error: None,
            hovered: None,
        }
    }

    fn start_daily_updater(&self) -> Result<(), String> {
        let output_path = self.cache_path.clone();
        thread::Builder::new()
            .name("github-trending-updater".to_owned())
            .spawn(move || loop {
                match Command::new("python3")
                    .arg("-c")
                    .arg(SCRAPER_SOURCE)
                    .env("FLOWORK_GITHUB_TRENDING_OUTPUT", &output_path)
                    .status()
                {
                    Ok(status) if status.success() => {}
                    Ok(status) => {
                        eprintln!("GitHub Trending updater exited with status {status}");
                    }
                    Err(error) => {
                        eprintln!("Could not run GitHub Trending updater: {error}");
                    }
                }
                thread::sleep(Duration::from_secs(6 * 60 * 60));
            })
            .map_err(|error| format!("could not start GitHub Trending updater: {error}"))?;
        Ok(())
    }

    pub(crate) fn input_rectangle(&self) -> (i32, i32, i32, i32) {
        self.layout.input_rectangle()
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
            "GITHUB / DAILY TRENDING",
            16.0,
            22.0,
            15.0,
            (0.52, 0.98, 1.0, 1.0),
            true,
        );

        if self.cache.repositories.is_empty() {
            let message = if self.cache.last_error.is_some() {
                "UPDATE FAILED - CHECK CONNECTION"
            } else {
                "LOADING DAILY REPOSITORIES..."
            };
            draw_text(cr, message, 17.0, 77.0, 10.0, (1.0, 1.0, 1.0, 1.0), false);
        } else {
            for (index, repository) in self.cache.repositories.iter().take(3).enumerate() {
                let row_top = ROW_START + index as f64 * ROW_HEIGHT;
                if self.hovered == Some(index) {
                    cairo_set_source_rgba(cr, 0.35, 0.96, 1.0, 0.95);
                    cairo_set_line_width(cr, 1.0);
                    cairo_rectangle(cr, 8.0, row_top - 3.0, PANEL_WIDTH - 16.0, ROW_HEIGHT - 2.0);
                    cairo_stroke(cr);
                }

                draw_text(
                    cr,
                    &format!("{:02}", index + 1),
                    17.0,
                    row_top + 11.0,
                    10.0,
                    (0.58, 0.98, 1.0, 1.0),
                    true,
                );
                draw_readable_text(
                    cr,
                    &truncate(&repository.full_name, 24),
                    40.0,
                    row_top + 11.0,
                    12.0,
                    (1.0, 1.0, 1.0, 1.0),
                    true,
                );
                draw_centered_text(
                    cr,
                    &format!("+{}/day", grouped_number(repository.stars_today)),
                    PANEL_WIDTH - 43.0,
                    row_top + 11.0,
                    10.0,
                    (1.0, 0.9, 0.52, 1.0),
                    true,
                );
                let details = if repository.description.is_empty() {
                    repository.language.clone()
                } else {
                    format!("{} · {}", repository.language, repository.description)
                };
                draw_text(
                    cr,
                    &truncate(&details, 48),
                    40.0,
                    row_top + 26.0,
                    9.5,
                    (0.94, 0.99, 1.0, 1.0),
                    false,
                );
            }
        }

        let status = if self.cache.last_error.is_some() {
            format!(
                "CACHED DATA - {}",
                self.cache
                    .updated_at
                    .as_deref()
                    .unwrap_or("UPDATE FAILED")
                    .chars()
                    .take(10)
                    .collect::<String>()
            )
        } else if let Some(updated_at) = self.cache.updated_at.as_deref() {
            format!(
                "UPDATED - {}",
                updated_at.chars().take(10).collect::<String>()
            )
        } else {
            "DAILY SNAPSHOT".to_owned()
        };
        draw_text(
            cr,
            &status,
            16.0,
            PANEL_HEIGHT - 11.0,
            9.0,
            (0.86, 0.97, 1.0, 1.0),
            false,
        );

        cairo_restore(cr);
        cairo_restore(cr);
    }

    pub(crate) fn pointer_motion(&mut self, x: f64, y: f64, screen_w: i32, screen_h: i32) -> bool {
        let point = self.logical_point(x, y, screen_w, screen_h);
        let hovered = if point_in_polygon(self.layout.corners, point) {
            self.layout
                .local_point(point)
                .and_then(|(local_x, local_y)| self.row_at(local_x, local_y))
        } else {
            None
        };
        let changed = self.hovered != hovered;
        self.hovered = hovered;
        changed
    }

    pub(crate) fn pointer_leave(&mut self) -> bool {
        self.hovered.take().is_some()
    }

    pub(crate) fn pointer_press(
        &self,
        button: u32,
        x: f64,
        y: f64,
        screen_w: i32,
        screen_h: i32,
    ) -> Result<bool, String> {
        if button != 1 {
            return Ok(false);
        }
        let point = self.logical_point(x, y, screen_w, screen_h);
        if !point_in_polygon(self.layout.corners, point) {
            return Ok(false);
        }
        let Some((local_x, local_y)) = self.layout.local_point(point) else {
            return Ok(false);
        };
        let Some(index) = self.row_at(local_x, local_y) else {
            return Ok(false);
        };
        self.open_repository(index)?;
        Ok(true)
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

    fn row_at(&self, x: f64, y: f64) -> Option<usize> {
        if !(0.0..=self.layout.width).contains(&x) {
            return None;
        }
        let row = ((y - ROW_START) / ROW_HEIGHT).floor();
        if row < 0.0 || row >= self.cache.repositories.len().min(3) as f64 {
            return None;
        }
        Some(row as usize)
    }

    fn logical_point(&self, x: f64, y: f64, screen_w: i32, screen_h: i32) -> Point {
        let transform = viewport_transform(screen_w, screen_h);
        Point {
            x: (x - transform.offset_x) / transform.scale,
            y: (y - transform.offset_y) / transform.scale,
        }
    }

    fn open_repository(&self, index: usize) -> Result<(), String> {
        let Some(repository) = self.cache.repositories.get(index) else {
            return Ok(());
        };
        let Some(full_name) = valid_repository_name(&repository.full_name) else {
            return Err(format!(
                "invalid repository name in cache: {}",
                repository.full_name
            ));
        };
        Command::new("xdg-open")
            .arg(format!("https://github.com/{full_name}"))
            .spawn()
            .map_err(|error| format!("could not open {full_name} in a browser: {error}"))?;
        Ok(())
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
        .ok_or_else(|| {
            "could not determine GitHub Trending widget settings directory".to_owned()
        })?;
    Ok(config_home.join(LAYOUT_RELATIVE_PATH))
}

fn validate_layout(layout: QuadLayout) -> Result<(), String> {
    layout.validate()?;
    if !(240.0..=900.0).contains(&layout.width) || !(150.0..=400.0).contains(&layout.height) {
        return Err("GitHub Trending widget layout is outside the supported size".to_owned());
    }
    Ok(())
}

fn read_cache(path: &Path) -> Result<Option<(TrendingCache, Vec<u8>)>, String> {
    let contents = match fs::read(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("could not read {}: {error}", path.display())),
    };
    let cache = serde_json::from_slice(&contents)
        .map_err(|error| format!("could not parse {}: {error}", path.display()))?;
    Ok(Some((cache, contents)))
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

fn grouped_number(value: u64) -> String {
    let digits = value.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, character) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(character);
    }
    grouped
}

fn valid_repository_name(value: &str) -> Option<&str> {
    let mut parts = value.split('/');
    let owner = parts.next()?;
    let repository = parts.next()?;
    if parts.next().is_some()
        || owner.is_empty()
        || repository.is_empty()
        || !owner
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
        || !repository.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
        })
    {
        return None;
    }
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_widget() -> GithubTrendingWidget {
        GithubTrendingWidget {
            layout: DEFAULT_LAYOUT,
            cache_path: PathBuf::new(),
            cache: TrendingCache::default(),
            cache_contents: None,
            last_read_error: None,
            hovered: None,
        }
    }

    #[test]
    fn formats_daily_star_counts_with_grouping() {
        assert_eq!(grouped_number(1_234_567), "1,234,567");
    }

    #[test]
    fn only_accepts_simple_github_repository_names() {
        assert_eq!(
            valid_repository_name("octocat/hello-world"),
            Some("octocat/hello-world")
        );
        assert_eq!(valid_repository_name("octocat/../other"), None);
        assert_eq!(valid_repository_name("https://example.com"), None);
    }

    #[test]
    fn reads_scraper_snapshot_json() {
        let cache: TrendingCache = serde_json::from_str(
            r#"{
                "attempted_on": "2026-12-11",
                "updated_at": "2026-12-11T18:00:00+00:00",
                "last_error": null,
                "repositories": [{
                    "full_name": "octocat/hello-world",
                    "description": "A test repository",
                    "language": "Rust",
                    "stars_today": 1234
                }]
            }"#,
        )
        .expect("scraper snapshot should parse");

        assert_eq!(cache.repositories.len(), 1);
        assert_eq!(cache.repositories[0].full_name, "octocat/hello-world");
        assert_eq!(cache.repositories[0].stars_today, 1234);
    }

    #[test]
    fn trending_panel_position_is_locked_to_panel_eight() {
        let mut widget = test_widget();
        let original_layout = widget.layout;
        assert!(validate_layout(original_layout).is_ok());
        assert_eq!(widget.input_rectangle(), (1723, 379, 293, 181));
        assert!(!widget.pointer_motion(1800.0, 420.0, 2560, 1080));
        assert_eq!(
            widget.pointer_press(1, 1800.0, 390.0, 2560, 1080),
            Ok(false)
        );
        assert_eq!(widget.layout, original_layout);
    }
}
