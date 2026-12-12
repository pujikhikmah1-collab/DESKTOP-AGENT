use crate::desktop_scene::{draw_readable_text, draw_text, viewport_transform};
use crate::ffi::*;
use crate::widget_geometry::{polygon_path, Point, QuadLayout};
use std::env;
use std::ffi::{c_void, CString};
use std::fs;
use std::io;
use std::path::PathBuf;

const PANEL_WIDTH: f64 = 425.0;
const PANEL_HEIGHT: f64 = 190.0;
const MIN_WIDTH: f64 = 300.0;
const MAX_WIDTH: f64 = 900.0;
const MIN_HEIGHT: f64 = 120.0;
const MAX_HEIGHT: f64 = 500.0;

const DEFAULT_LAYOUT: QuadLayout = QuadLayout {
    width: PANEL_WIDTH,
    height: PANEL_HEIGHT,
    corners: [
        Point { x: 740.0, y: 820.0 },
        Point {
            x: 1165.0,
            y: 820.0,
        },
        Point {
            x: 1165.0,
            y: 1010.0,
        },
        Point {
            x: 740.0,
            y: 1010.0,
        },
    ],
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct StorageSnapshot {
    used_bytes: u64,
    total_bytes: u64,
    available_bytes: u64,
}

pub(crate) struct StorageWidget {
    layout: QuadLayout,
    snapshot: Option<StorageSnapshot>,
    last_error: Option<String>,
}

impl StorageWidget {
    pub(crate) fn new() -> Result<Self, String> {
        let config_path = config_path()?;
        let layout = match fs::read(&config_path) {
            Ok(contents) => serde_json::from_slice::<QuadLayout>(&contents).map_err(|error| {
                format!(
                    "could not parse storage widget settings {}: {error}",
                    config_path.display()
                )
            })?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => DEFAULT_LAYOUT,
            Err(error) => {
                return Err(format!(
                    "could not read storage widget settings {}: {error}",
                    config_path.display()
                ))
            }
        };
        validate_layout(layout)?;
        Ok(Self::with_layout(layout))
    }

    pub(crate) fn fallback() -> Self {
        Self::with_layout(DEFAULT_LAYOUT)
    }

    fn with_layout(layout: QuadLayout) -> Self {
        Self {
            layout,
            snapshot: None,
            last_error: None,
        }
    }

    pub(crate) fn screen_bounds(&self, screen_w: i32, screen_h: i32) -> (f64, f64, f64, f64) {
        screen_bounds(self.layout, screen_w, screen_h)
    }

    pub(crate) unsafe fn draw(&self, cr: *mut c_void, screen_w: i32, screen_h: i32) {
        cairo_save(cr);
        viewport_transform(screen_w, screen_h).apply(cr);
        cairo_save(cr);
        polygon_path(cr, self.layout.corners);
        cairo_clip(cr);
        cairo_transform(cr, &self.layout.content_transform());

        draw_readable_text(cr, "STORAGE", 14.0, 25.0, 14.0, (0.5, 0.96, 1.0, 1.0), true);
        draw_text(
            cr,
            "ROOT FILESYSTEM  /",
            15.0,
            49.0,
            9.0,
            (0.7, 0.88, 1.0, 0.95),
            true,
        );

        if let Some(snapshot) = self.snapshot {
            let used_percent = used_percent(snapshot);
            draw_readable_text(
                cr,
                &format!("{used_percent:.0}%"),
                self.layout.width - 80.0,
                51.0,
                24.0,
                (1.0, 0.69, 0.28, 1.0),
                true,
            );
            draw_text(
                cr,
                &format!(
                    "{} used of {}",
                    format_gib(snapshot.used_bytes),
                    format_gib(snapshot.total_bytes)
                ),
                16.0,
                91.0,
                18.0,
                (0.58, 0.92, 1.0, 1.0),
                true,
            );
            draw_text(
                cr,
                &format!("{} available", format_gib(snapshot.available_bytes)),
                16.0,
                120.0,
                12.0,
                (0.6, 1.0, 0.68, 0.95),
                true,
            );
            let bar_left = 16.0;
            let bar_right = self.layout.width - 16.0;
            let bar_y = 150.0;
            cairo_set_line_width(cr, 5.0);
            cairo_move_to(cr, bar_left, bar_y);
            cairo_line_to(cr, bar_right, bar_y);
            cairo_set_source_rgba(cr, 0.72, 0.88, 1.0, 0.28);
            cairo_stroke(cr);
            cairo_move_to(cr, bar_left, bar_y);
            cairo_line_to(
                cr,
                bar_left + (bar_right - bar_left) * (used_percent / 100.0).clamp(0.0, 1.0),
                bar_y,
            );
            cairo_set_source_rgba(cr, 1.0, 0.69, 0.28, 0.95);
            cairo_stroke(cr);
        } else if let Some(error) = &self.last_error {
            draw_text(
                cr,
                &format!("Storage unavailable: {}", shorten(error, 48)),
                16.0,
                92.0,
                12.0,
                (1.0, 0.48, 0.5, 1.0),
                true,
            );
        } else {
            draw_text(
                cr,
                "Reading filesystem usage...",
                16.0,
                92.0,
                12.0,
                (0.78, 0.88, 1.0, 0.9),
                true,
            );
        }

        cairo_restore(cr);
        cairo_restore(cr);
    }

    pub(crate) fn refresh(&mut self) -> (bool, Option<String>) {
        match read_storage() {
            Ok(snapshot) => {
                let changed = self
                    .snapshot
                    .is_none_or(|previous| display_changed(previous, snapshot))
                    || self.last_error.is_some();
                self.snapshot = Some(snapshot);
                self.last_error = None;
                (changed, None)
            }
            Err(error) => {
                let changed = self.last_error.as_ref() != Some(&error);
                self.snapshot = None;
                self.last_error = Some(error.clone());
                (changed, changed.then_some(error))
            }
        }
    }
}

fn used_percent(snapshot: StorageSnapshot) -> f64 {
    if snapshot.total_bytes == 0 {
        0.0
    } else {
        snapshot.used_bytes as f64 / snapshot.total_bytes as f64 * 100.0
    }
}

fn display_changed(previous: StorageSnapshot, current: StorageSnapshot) -> bool {
    used_percent(previous).round() != used_percent(current).round()
        || format_gib(previous.used_bytes) != format_gib(current.used_bytes)
        || format_gib(previous.total_bytes) != format_gib(current.total_bytes)
        || format_gib(previous.available_bytes) != format_gib(current.available_bytes)
}

fn read_storage() -> Result<StorageSnapshot, String> {
    let path = CString::new("/").expect("root path has no null bytes");
    let mut stats = std::mem::MaybeUninit::<libc::statvfs>::zeroed();
    let result = unsafe { libc::statvfs(path.as_ptr(), stats.as_mut_ptr()) };
    if result != 0 {
        return Err(format!(
            "could not read filesystem usage: {}",
            io::Error::last_os_error()
        ));
    }
    let stats = unsafe { stats.assume_init() };
    let block_size = stats.f_frsize.max(stats.f_bsize) as u64;
    if block_size == 0 {
        return Err("filesystem reported an invalid block size".to_owned());
    }
    let total_bytes = (stats.f_blocks as u64).saturating_mul(block_size);
    let free_bytes = (stats.f_bfree as u64).saturating_mul(block_size);
    let available_bytes = (stats.f_bavail as u64).saturating_mul(block_size);
    Ok(StorageSnapshot {
        used_bytes: total_bytes.saturating_sub(free_bytes),
        total_bytes,
        available_bytes,
    })
}

fn format_gib(bytes: u64) -> String {
    format!("{:.1} GiB", bytes as f64 / 1024_f64.powi(3))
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

fn validate_layout(layout: QuadLayout) -> Result<(), String> {
    layout.validate()?;
    if !(MIN_WIDTH..=MAX_WIDTH).contains(&layout.width)
        || !(MIN_HEIGHT..=MAX_HEIGHT).contains(&layout.height)
    {
        return Err("storage widget layout is outside the supported size".to_owned());
    }
    Ok(())
}

fn config_path() -> Result<PathBuf, String> {
    let config_home = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .ok_or_else(|| "could not determine storage widget settings directory".to_owned())?;
    Ok(config_home.join("flowork").join("storage-widget.json"))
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

#[cfg(test)]
mod tests {
    use super::{
        display_changed, format_gib, read_storage, validate_layout, StorageSnapshot, DEFAULT_LAYOUT,
    };

    #[test]
    fn storage_snapshot_reports_a_valid_root_volume() {
        let snapshot = read_storage().expect("read root storage");
        assert!(snapshot.total_bytes > 0);
        assert!(snapshot.used_bytes <= snapshot.total_bytes);
        assert!(snapshot.available_bytes <= snapshot.total_bytes);
    }

    #[test]
    fn byte_format_uses_gibibytes() {
        assert_eq!(format_gib(1024_u64.pow(3)), "1.0 GiB");
    }

    #[test]
    fn storage_widget_keeps_its_locked_default_position() {
        assert!(validate_layout(DEFAULT_LAYOUT).is_ok());
        assert_eq!(DEFAULT_LAYOUT.input_rectangle(), (740, 820, 425, 190));
    }

    #[test]
    fn sub_display_filesystem_changes_do_not_request_a_redraw() {
        let gib = 1024_u64.pow(3);
        let previous = StorageSnapshot {
            used_bytes: 40 * gib,
            total_bytes: 100 * gib,
            available_bytes: 60 * gib,
        };
        let current = StorageSnapshot {
            used_bytes: previous.used_bytes + 1024,
            available_bytes: previous.available_bytes - 1024,
            ..previous
        };
        let visible_change = StorageSnapshot {
            used_bytes: previous.used_bytes + gib / 10,
            available_bytes: previous.available_bytes - gib / 10,
            ..previous
        };

        assert!(!display_changed(previous, current));
        assert!(display_changed(previous, visible_change));
    }
}
