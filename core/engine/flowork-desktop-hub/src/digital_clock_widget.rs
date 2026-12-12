use crate::desktop_scene::{draw_text, viewport_transform};
use crate::ffi::*;
use crate::widget_geometry::{polygon_path, Point, QuadLayout};
use std::env;
use std::ffi::c_void;
use std::fs;
use std::io;
use std::mem::MaybeUninit;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const MIN_WIDTH: f64 = 240.0;
const MAX_WIDTH: f64 = 900.0;
const MIN_HEIGHT: f64 = 100.0;
const MAX_HEIGHT: f64 = 360.0;
const DEFAULT_LAYOUT: QuadLayout = QuadLayout {
    width: 520.0,
    height: 180.0,
    corners: [
        Point { x: 283.0, y: 187.0 },
        Point { x: 803.0, y: 187.0 },
        Point { x: 803.0, y: 367.0 },
        Point { x: 283.0, y: 367.0 },
    ],
};

pub(crate) struct DigitalClockWidget {
    layout: QuadLayout,
}

impl DigitalClockWidget {
    pub(crate) fn new() -> Result<Self, String> {
        let config_path = config_path()?;
        let layout = match fs::read(&config_path) {
            Ok(contents) => serde_json::from_slice::<QuadLayout>(&contents).map_err(|error| {
                format!(
                    "could not parse digital clock settings {}: {error}",
                    config_path.display()
                )
            })?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => DEFAULT_LAYOUT,
            Err(error) => {
                return Err(format!(
                    "could not read digital clock settings {}: {error}",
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
        Self { layout }
    }

    pub(crate) unsafe fn draw(&self, cr: *mut c_void, screen_w: i32, screen_h: i32) {
        cairo_save(cr);
        viewport_transform(screen_w, screen_h).apply(cr);
        cairo_save(cr);
        polygon_path(cr, self.layout.corners);
        cairo_clip(cr);
        cairo_transform(cr, &self.layout.content_transform());
        draw_clock_contents(cr, self.layout.width, self.layout.height);
        cairo_restore(cr);
        cairo_restore(cr);
    }
}

fn validate_layout(layout: QuadLayout) -> Result<(), String> {
    layout.validate()?;
    if !(MIN_WIDTH..=MAX_WIDTH).contains(&layout.width)
        || !(MIN_HEIGHT..=MAX_HEIGHT).contains(&layout.height)
    {
        return Err("digital clock widget layout is outside the supported size".to_owned());
    }
    Ok(())
}

fn config_path() -> Result<PathBuf, String> {
    let config_home = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .ok_or_else(|| "could not determine digital clock settings directory".to_owned())?;
    Ok(config_home.join("flowork").join("digital-clock.json"))
}

unsafe fn draw_clock_contents(cr: *mut c_void, width: f64, height: f64) {
    let (hour, minute, second, weekday, date) = local_time_parts();
    let size = height * 0.31;
    let y = height * 0.58;
    let start_x = width * 0.06;
    draw_text(
        cr,
        &format!("{hour:02}"),
        start_x,
        y,
        size,
        (0.28, 0.92, 1.0, 0.98),
        true,
    );
    draw_text(
        cr,
        ":",
        start_x + width * 0.165,
        y,
        size,
        (1.0, 1.0, 1.0, 0.92),
        true,
    );
    draw_text(
        cr,
        &format!("{minute:02}"),
        start_x + width * 0.205,
        y,
        size,
        (1.0, 0.58, 0.82, 0.98),
        true,
    );
    draw_text(
        cr,
        ":",
        start_x + width * 0.37,
        y,
        size,
        (1.0, 1.0, 1.0, 0.92),
        true,
    );
    draw_text(
        cr,
        &format!("{second:02}"),
        start_x + width * 0.41,
        y,
        size,
        (1.0, 0.82, 0.38, 0.98),
        true,
    );
    draw_text(
        cr,
        &format!("{weekday}, {date}"),
        width * 0.075,
        height * 0.82,
        height * 0.105,
        (0.72, 0.92, 1.0, 0.92),
        false,
    );
}

fn local_time_parts() -> (u32, u32, u32, &'static str, String) {
    let mut now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as libc::time_t;
    let mut tm = MaybeUninit::<libc::tm>::zeroed();
    let tm_ptr = unsafe { libc::localtime_r(&mut now, tm.as_mut_ptr()) };
    if tm_ptr.is_null() {
        return (0, 0, 0, "SUN", "JAN 01".to_owned());
    }
    let tm = unsafe { tm.assume_init() };
    let weekdays = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];
    let months = [
        "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
    ];
    let weekday = weekdays.get(tm.tm_wday as usize).copied().unwrap_or("SUN");
    let month = months.get(tm.tm_mon as usize).copied().unwrap_or("JAN");
    (
        tm.tm_hour as u32,
        tm.tm_min as u32,
        tm.tm_sec as u32,
        weekday,
        format!("{month} {:02}", tm.tm_mday),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_layout_is_valid() {
        assert!(validate_layout(DEFAULT_LAYOUT).is_ok());
    }

    #[test]
    fn default_clock_does_not_overlap_the_trending_panel() {
        assert!(DEFAULT_LAYOUT.corners[1].x < 1723.0);
    }
}
