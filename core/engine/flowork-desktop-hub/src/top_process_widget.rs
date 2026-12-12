use crate::desktop_scene::{draw_readable_text, viewport_transform};
use crate::ffi::*;
use crate::widget_geometry::{point_in_polygon, polygon_path, Point, QuadLayout};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;

const MIN_WIDTH: f64 = 300.0;
const MAX_WIDTH: f64 = 900.0;
const MIN_HEIGHT: f64 = 150.0;
const MAX_HEIGHT: f64 = 450.0;
const PROCESS_ROW_COUNT: usize = 3;
const PROCESS_ROW_HEIGHT: f64 = 28.0;

const DEFAULT_LAYOUT: QuadLayout = QuadLayout {
    width: 425.0,
    height: 180.0,
    corners: [
        Point { x: 297.0, y: 628.0 },
        Point { x: 722.0, y: 628.0 },
        Point { x: 722.0, y: 808.0 },
        Point { x: 297.0, y: 808.0 },
    ],
};

#[derive(Clone, Debug, PartialEq)]
struct ProcessStats {
    pid: u32,
    name: String,
    cpu_percent: f64,
}

struct ProcessSnapshot {
    process_count: usize,
    process_ticks: HashMap<u32, u64>,
    top_processes: Vec<ProcessStats>,
}

#[derive(Clone, Copy)]
struct DragState {
    start_point: Point,
    start_layout: QuadLayout,
}

pub(crate) struct TopProcessWidget {
    layout: QuadLayout,
    config_path: Option<PathBuf>,
    drag: Option<DragState>,
    previous_total_ticks: Option<u64>,
    previous_process_ticks: HashMap<u32, u64>,
    process_count: usize,
    top_processes: Vec<ProcessStats>,
    last_error: Option<String>,
}

impl TopProcessWidget {
    pub(crate) fn new() -> Result<Self, String> {
        let config_path = config_path()?;
        let layout = match fs::read(&config_path) {
            Ok(contents) => serde_json::from_slice::<QuadLayout>(&contents).map_err(|error| {
                format!(
                    "could not parse top-process widget settings {}: {error}",
                    config_path.display()
                )
            })?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => DEFAULT_LAYOUT,
            Err(error) => {
                return Err(format!(
                    "could not read top-process widget settings {}: {error}",
                    config_path.display()
                ))
            }
        };
        validate_layout(layout)?;
        Ok(Self::empty(layout, Some(config_path)))
    }

    pub(crate) fn fallback() -> Self {
        Self::empty(DEFAULT_LAYOUT, None)
    }

    fn empty(layout: QuadLayout, config_path: Option<PathBuf>) -> Self {
        Self {
            layout,
            config_path,
            drag: None,
            previous_total_ticks: None,
            previous_process_ticks: HashMap::new(),
            process_count: 0,
            top_processes: Vec::new(),
            last_error: None,
        }
    }

    pub(crate) fn input_rectangle(&self) -> (i32, i32, i32, i32) {
        self.layout.input_rectangle()
    }

    pub(crate) unsafe fn draw(&self, cr: *mut std::ffi::c_void, screen_w: i32, screen_h: i32) {
        cairo_save(cr);
        viewport_transform(screen_w, screen_h).apply(cr);
        cairo_save(cr);
        polygon_path(cr, self.layout.corners);
        cairo_clip(cr);
        cairo_transform(cr, &self.layout.content_transform());
        draw_process_contents(self, cr);
        cairo_restore(cr);
    }

    pub(crate) fn pointer_press(
        &mut self,
        button: u32,
        x: f64,
        y: f64,
        screen_w: i32,
        screen_h: i32,
    ) -> Result<(bool, bool), String> {
        if button != 1 {
            return Ok((false, false));
        }

        let point = self.logical_point(x, y, screen_w, screen_h);
        if point_in_polygon(self.layout.corners, point) {
            self.drag = Some(DragState {
                start_point: point,
                start_layout: self.layout,
            });
            Ok((true, false))
        } else {
            Ok((false, false))
        }
    }

    pub(crate) fn pointer_motion(
        &mut self,
        x: f64,
        y: f64,
        screen_w: i32,
        screen_h: i32,
    ) -> (bool, bool) {
        let mut layout_changed = false;
        if let Some(drag) = self.drag {
            let pointer = self.logical_point(x, y, screen_w, screen_h);
            let mut candidate = drag.start_layout;
            let delta_x = pointer.x - drag.start_point.x;
            let delta_y = pointer.y - drag.start_point.y;
            for (corner, start) in candidate.corners.iter_mut().zip(drag.start_layout.corners) {
                *corner = Point {
                    x: start.x + delta_x,
                    y: start.y + delta_y,
                };
            }
            if validate_layout(candidate).is_ok() {
                self.layout = candidate;
            }
            layout_changed = self.layout != drag.start_layout;
        }
        (layout_changed, layout_changed)
    }

    pub(crate) fn pointer_release(&mut self) -> Result<bool, String> {
        if let Some(drag) = self.drag.take() {
            if self.layout == drag.start_layout {
                return Ok(false);
            }
            self.save_layout()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub(crate) fn refresh(&mut self) -> (bool, Option<String>) {
        let result = read_total_cpu_ticks().and_then(|total_ticks| {
            let total_delta = self
                .previous_total_ticks
                .filter(|previous| total_ticks > *previous)
                .map(|previous| total_ticks - previous);
            read_process_snapshot(&self.previous_process_ticks, total_delta)
                .map(|snapshot| (total_ticks, snapshot))
        });
        let mut changed = false;
        match result {
            Ok((total_ticks, snapshot)) => {
                changed |= self.process_count != snapshot.process_count
                    || self.top_processes != snapshot.top_processes;
                self.previous_total_ticks = Some(total_ticks);
                self.previous_process_ticks = snapshot.process_ticks;
                self.process_count = snapshot.process_count;
                self.top_processes = snapshot.top_processes;
                self.last_error = None;
            }
            Err(error) => {
                let report = self.last_error.as_ref() != Some(&error);
                self.last_error = Some(error.clone());
                return (changed, report.then_some(error));
            }
        }
        (changed, None)
    }

    fn logical_point(&self, x: f64, y: f64, screen_w: i32, screen_h: i32) -> Point {
        let transform = viewport_transform(screen_w, screen_h);
        Point {
            x: (x - transform.offset_x) / transform.scale,
            y: (y - transform.offset_y) / transform.scale,
        }
    }

    fn save_layout(&self) -> Result<(), String> {
        let path = self
            .config_path
            .as_ref()
            .ok_or_else(|| "top-process widget settings path is unavailable".to_owned())?;
        validate_layout(self.layout)?;
        let parent = path
            .parent()
            .ok_or_else(|| format!("invalid settings path: {}", path.display()))?;
        fs::create_dir_all(parent)
            .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
        let temporary_path = path.with_extension("json.tmp");
        let serialized = serde_json::to_vec_pretty(&self.layout)
            .map_err(|error| format!("could not serialize top-process settings: {error}"))?;
        fs::write(&temporary_path, serialized)
            .map_err(|error| format!("could not write {}: {error}", temporary_path.display()))?;
        fs::rename(&temporary_path, path)
            .map_err(|error| format!("could not save {}: {error}", path.display()))
    }
}

fn validate_layout(layout: QuadLayout) -> Result<(), String> {
    if !(MIN_WIDTH..=MAX_WIDTH).contains(&layout.width)
        || !(MIN_HEIGHT..=MAX_HEIGHT).contains(&layout.height)
    {
        return Err("top-process widget size is outside the supported range".to_owned());
    }
    layout.validate().map(|_| ())
}

fn config_path() -> Result<PathBuf, String> {
    let base = if let Some(path) = env::var_os("XDG_CONFIG_HOME") {
        PathBuf::from(path)
    } else if let Some(home) = env::var_os("HOME") {
        PathBuf::from(home).join(".config")
    } else {
        return Err("neither XDG_CONFIG_HOME nor HOME is available".to_owned());
    };
    Ok(base
        .join("floworkos")
        .join("widgets")
        .join("top-processes.json"))
}

fn read_total_cpu_ticks() -> Result<u64, String> {
    let contents = fs::read_to_string("/proc/stat")
        .map_err(|error| format!("could not read aggregate CPU statistics: {error}"))?;
    let line = contents
        .lines()
        .find(|line| line.starts_with("cpu "))
        .ok_or_else(|| "aggregate CPU statistics are missing".to_owned())?;
    line.split_whitespace()
        .skip(1)
        .try_fold(0_u64, |total, value| {
            let ticks = value
                .parse::<u64>()
                .map_err(|error| format!("invalid aggregate CPU tick count: {error}"))?;
            total
                .checked_add(ticks)
                .ok_or_else(|| "aggregate CPU tick total overflowed".to_owned())
        })
}

fn parse_process_stat(contents: &str) -> Result<(String, u64), String> {
    let open = contents
        .find('(')
        .ok_or_else(|| "process statistics do not contain a command name".to_owned())?;
    let close = contents
        .rfind(')')
        .filter(|close| *close > open)
        .ok_or_else(|| "process statistics have an invalid command field".to_owned())?;
    let name = contents[open + 1..close]
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect::<String>()
        .trim()
        .to_owned();
    let fields = contents[close + 1..].split_whitespace().collect::<Vec<_>>();
    let user_ticks = fields
        .get(11)
        .ok_or_else(|| "process statistics omit user CPU time".to_owned())?
        .parse::<u64>()
        .map_err(|error| format!("invalid process user CPU time: {error}"))?;
    let system_ticks = fields
        .get(12)
        .ok_or_else(|| "process statistics omit system CPU time".to_owned())?
        .parse::<u64>()
        .map_err(|error| format!("invalid process system CPU time: {error}"))?;
    let total_ticks = user_ticks
        .checked_add(system_ticks)
        .ok_or_else(|| "process CPU time overflowed".to_owned())?;
    Ok((
        if name.is_empty() {
            "unknown".to_owned()
        } else {
            name
        },
        total_ticks,
    ))
}

fn read_process_snapshot(
    previous_ticks: &HashMap<u32, u64>,
    total_delta: Option<u64>,
) -> Result<ProcessSnapshot, String> {
    let entries = fs::read_dir("/proc")
        .map_err(|error| format!("could not inspect running processes: {error}"))?;
    let mut process_ticks = HashMap::new();
    let mut top_processes = Vec::new();
    let mut process_count = 0;
    for entry in entries {
        let entry = entry.map_err(|error| format!("could not inspect a process entry: {error}"))?;
        let file_name = entry.file_name();
        let Some(pid) = file_name
            .to_str()
            .and_then(|value| value.parse::<u32>().ok())
        else {
            continue;
        };
        let stat_path = entry.path().join("stat");
        let contents = match fs::read(&stat_path) {
            Ok(contents) => contents,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
                ) =>
            {
                continue;
            }
            Err(error) => {
                return Err(format!(
                    "could not read process statistics {}: {error}",
                    stat_path.display()
                ))
            }
        };
        let contents = String::from_utf8_lossy(&contents);
        let (name, ticks) = parse_process_stat(&contents)
            .map_err(|error| format!("could not parse {}: {error}", stat_path.display()))?;
        process_count += 1;
        process_ticks.insert(pid, ticks);
        if let (Some(total_delta), Some(previous)) = (
            total_delta.filter(|delta| *delta > 0),
            previous_ticks.get(&pid),
        ) {
            if ticks >= *previous {
                top_processes.push(ProcessStats {
                    pid,
                    name,
                    cpu_percent: (ticks - previous) as f64 * 100.0 / total_delta as f64,
                });
            }
        }
    }
    top_processes.sort_by(|left, right| {
        right
            .cpu_percent
            .total_cmp(&left.cpu_percent)
            .then_with(|| left.pid.cmp(&right.pid))
    });
    top_processes.truncate(PROCESS_ROW_COUNT);
    Ok(ProcessSnapshot {
        process_count,
        process_ticks,
        top_processes,
    })
}

unsafe fn draw_process_contents(widget: &TopProcessWidget, cr: *mut std::ffi::c_void) {
    let width = widget.layout.width;
    let cyan = (0.34, 1.0, 1.0, 1.0);
    let label = (0.9, 0.98, 1.0, 1.0);
    draw_readable_text(
        cr,
        "TOP CPU PROCESSES",
        16.0,
        31.0,
        18.0,
        (1.0, 0.79, 1.0, 1.0),
        true,
    );
    draw_readable_text(
        cr,
        &format!("{} RUNNING", widget.process_count),
        width - 112.0,
        30.0,
        12.0,
        (0.38, 1.0, 0.58, 1.0),
        true,
    );
    draw_readable_text(cr, "CPU SHARE  /  SYSTEM", 16.0, 53.0, 12.0, label, true);
    draw_readable_text(cr, "PROCESS", 16.0, 75.0, 11.0, label, true);
    draw_readable_text(cr, "PID", width - 120.0, 75.0, 11.0, label, true);
    draw_readable_text(cr, "CPU%", width - 57.0, 75.0, 11.0, label, true);

    if widget.top_processes.is_empty() {
        draw_readable_text(
            cr,
            if widget.process_count == 0 {
                "PROCESS DATA UNAVAILABLE"
            } else {
                "SAMPLING CPU USAGE..."
            },
            16.0,
            108.0,
            14.0,
            cyan,
            true,
        );
        return;
    }

    let colors = [
        (1.0, 0.42, 0.62, 1.0),
        (1.0, 0.77, 0.24, 1.0),
        (0.3, 0.9, 1.0, 1.0),
    ];
    for (index, process) in widget.top_processes.iter().enumerate() {
        let baseline = 103.0 + index as f64 * PROCESS_ROW_HEIGHT;
        let color = colors[index.min(colors.len() - 1)];
        draw_readable_text(
            cr,
            &display_process_name(&process.name),
            16.0,
            baseline,
            14.0,
            color,
            true,
        );
        draw_readable_text(
            cr,
            &process.pid.to_string(),
            width - 120.0,
            baseline,
            13.0,
            (0.84, 0.66, 1.0, 1.0),
            true,
        );
        draw_readable_text(
            cr,
            &format!("{:.1}%", process.cpu_percent),
            width - 57.0,
            baseline,
            13.0,
            color,
            true,
        );
    }
}

fn display_process_name(name: &str) -> String {
    let mut characters = name.chars();
    let mut displayed = characters.by_ref().take(24).collect::<String>();
    if characters.next().is_some() {
        displayed.push_str("...");
    }
    displayed
}

#[cfg(test)]
mod tests {
    use super::{
        parse_process_stat, read_process_snapshot, validate_layout, TopProcessWidget,
        DEFAULT_LAYOUT, PROCESS_ROW_COUNT,
    };
    use crate::widget_geometry::{Point, QuadLayout};
    use std::collections::HashMap;
    use std::fs;
    use std::path::PathBuf;

    fn test_widget(config_path: PathBuf) -> TopProcessWidget {
        TopProcessWidget::empty(DEFAULT_LAYOUT, Some(config_path))
    }

    #[test]
    fn parses_process_cpu_ticks_with_parentheses_in_command_name() {
        let (name, ticks) =
            parse_process_stat("123 (worker (helper)) R 1 2 3 4 5 6 7 8 9 10 101 7 0 0")
                .expect("valid process statistics");
        assert_eq!(name, "worker (helper)");
        assert_eq!(ticks, 108);
    }

    #[test]
    fn process_snapshot_counts_processes_and_ranks_cpu_usage() {
        let first = read_process_snapshot(&HashMap::new(), None).expect("first process sample");
        assert!(first.process_count > 0);
        assert!(first.top_processes.is_empty());

        let second = read_process_snapshot(&first.process_ticks, Some(10_000))
            .expect("second process sample");
        assert!(second.process_count > 0);
        assert!(!second.top_processes.is_empty());
        assert!(second.top_processes.len() <= PROCESS_ROW_COUNT);
        assert!(second
            .top_processes
            .windows(2)
            .all(|pair| pair[0].cpu_percent >= pair[1].cpu_percent));
    }

    #[test]
    fn right_click_does_not_open_an_editor_and_drag_persists_position() {
        let directory = std::env::temp_dir().join(format!(
            "flowork-top-process-widget-test-{}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).expect("temporary settings directory");
        let config_path = directory.join("top-processes.json");
        let mut widget = test_widget(config_path.clone());
        let center = widget
            .layout
            .point_from_local(widget.layout.width * 0.5, widget.layout.height * 0.5);
        assert_eq!(
            widget.pointer_press(3, center.x, center.y, 2560, 1080),
            Ok((false, false))
        );
        let before = widget.layout;
        let target = Point {
            x: center.x + 14.0,
            y: center.y + 10.0,
        };
        assert_eq!(
            widget.pointer_press(1, center.x, center.y, 2560, 1080),
            Ok((true, false))
        );
        assert_eq!(
            widget.pointer_motion(target.x, target.y, 2560, 1080),
            (true, true)
        );
        assert_eq!(widget.pointer_release(), Ok(true));
        for (moved, original) in widget.layout.corners.iter().zip(before.corners) {
            assert_eq!(moved.x, original.x + 14.0);
            assert_eq!(moved.y, original.y + 10.0);
        }
        assert!(validate_layout(widget.layout).is_ok());
        let saved: QuadLayout =
            serde_json::from_slice(&fs::read(&config_path).expect("saved widget layout"))
                .expect("valid saved layout");
        assert_eq!(saved, widget.layout);
        fs::remove_file(config_path).expect("remove temporary settings");
        fs::remove_dir(directory).expect("remove temporary directory");
    }

    #[test]
    fn top_process_widget_keeps_its_independent_position() {
        let mut widget = TopProcessWidget::fallback();
        let original = widget.layout;
        assert_eq!(widget.input_rectangle(), original.input_rectangle());
        let center = original.point_from_local(original.width * 0.5, original.height * 0.5);
        assert_eq!(
            widget.pointer_press(3, center.x, center.y, 2560, 1080),
            Ok((false, false))
        );
        assert_eq!(widget.input_rectangle(), original.input_rectangle());
    }
}
