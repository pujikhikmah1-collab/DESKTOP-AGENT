use crate::desktop_scene::{draw_readable_text, viewport_transform};
use crate::ffi::*;
use crate::widget_geometry::{point_in_polygon, polygon_path, Point, QuadLayout};
use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

const MIN_WIDTH: f64 = 300.0;
const MAX_WIDTH: f64 = 900.0;
const MIN_HEIGHT: f64 = 170.0;
const MAX_HEIGHT: f64 = 650.0;
const HISTORY_LENGTH: usize = 32;

const DEFAULT_LAYOUT: QuadLayout = QuadLayout {
    width: 425.0,
    height: 214.0,
    corners: [
        Point { x: 297.0, y: 396.0 },
        Point { x: 722.0, y: 396.0 },
        Point { x: 722.0, y: 610.0 },
        Point { x: 297.0, y: 610.0 },
    ],
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct MemoryStats {
    used_mib: u64,
    total_mib: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct GpuStats {
    usage_percent: Option<f64>,
    vram_used_mib: Option<u64>,
    vram_total_mib: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Control {
    Card(usize),
}

#[derive(Clone, Copy)]
struct DragState {
    start_point: Point,
    start_layout: QuadLayout,
}

pub(crate) struct SystemStatsWidget {
    layout: QuadLayout,
    config_path: Option<PathBuf>,
    hovered: Option<Control>,
    drag: Option<DragState>,
    gpu_worker_running: bool,
    cpu_ticks: Option<(u64, u64)>,
    cpu_usage: Option<f64>,
    memory: Option<MemoryStats>,
    gpu: Option<GpuStats>,
    gpu_receiver: Receiver<Result<Option<GpuStats>, String>>,
    history: [Vec<f64>; 3],
    last_error: Option<String>,
}

impl SystemStatsWidget {
    pub(crate) fn new() -> Result<Self, String> {
        let config_path = config_path()?;
        let layout = match fs::read(&config_path) {
            Ok(contents) => serde_json::from_slice::<QuadLayout>(&contents).map_err(|error| {
                format!(
                    "could not parse system stats settings {}: {error}",
                    config_path.display()
                )
            })?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => DEFAULT_LAYOUT,
            Err(error) => {
                return Err(format!(
                    "could not read system stats settings {}: {error}",
                    config_path.display()
                ))
            }
        };
        Self::with_layout(config_path, layout)
    }

    pub(crate) fn with_defaults() -> Result<Self, String> {
        Self::with_layout(config_path()?, DEFAULT_LAYOUT)
    }

    pub(crate) fn fallback() -> Self {
        let (_, gpu_receiver) = mpsc::channel();
        Self::empty(DEFAULT_LAYOUT, None, gpu_receiver, false)
    }

    fn with_layout(config_path: PathBuf, layout: QuadLayout) -> Result<Self, String> {
        let layout = normalize_stats_layout(layout)?;
        validate_stats_layout(layout)?;
        let (sender, gpu_receiver) = mpsc::channel();
        thread::Builder::new()
            .name("flowork-gpu-monitor".to_owned())
            .spawn(move || loop {
                if sender.send(read_gpu_stats()).is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(500));
            })
            .map_err(|error| format!("could not start GPU telemetry worker: {error}"))?;

        Ok(Self::empty(layout, Some(config_path), gpu_receiver, true))
    }

    fn empty(
        layout: QuadLayout,
        config_path: Option<PathBuf>,
        gpu_receiver: Receiver<Result<Option<GpuStats>, String>>,
        gpu_worker_running: bool,
    ) -> Self {
        Self {
            layout,
            config_path,
            hovered: None,
            drag: None,
            gpu_worker_running,
            cpu_ticks: None,
            cpu_usage: None,
            memory: None,
            gpu: None,
            gpu_receiver,
            history: std::array::from_fn(|_| Vec::new()),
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
        draw_stats_contents(self, cr);
        cairo_restore(cr);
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
            if candidate.validate().is_ok() {
                self.layout = candidate;
            }
            layout_changed = self.layout != drag.start_layout;
        }
        let next_hover = if self.drag.is_none() {
            let point = self.logical_point(x, y, screen_w, screen_h);
            if point_in_polygon(self.layout.corners, point) {
                self.layout
                    .local_point(point)
                    .and_then(|(local_x, local_y)| {
                        card_at(self.layout.width, self.layout.height, local_x, local_y)
                            .map(Control::Card)
                    })
            } else {
                None
            }
        } else {
            None
        };
        let redraw = layout_changed || self.hovered != next_hover;
        self.hovered = next_hover;
        (redraw, layout_changed)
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

    pub(crate) fn pointer_leave(&mut self) -> bool {
        self.hovered.take().is_some()
    }

    pub(crate) fn refresh(&mut self) -> (bool, Option<String>) {
        let mut errors = Vec::new();
        let mut changed = false;
        match fs::read_to_string("/proc/stat")
            .map_err(|error| format!("could not read CPU statistics: {error}"))
            .and_then(|contents| parse_cpu_ticks(&contents))
        {
            Ok(ticks) => {
                if let Some((previous_total, previous_idle)) = self.cpu_ticks {
                    let (total, idle) = ticks;
                    if total > previous_total {
                        let delta_total = total - previous_total;
                        let delta_idle = idle.saturating_sub(previous_idle).min(delta_total);
                        let usage = (100.0 * (delta_total - delta_idle) as f64
                            / delta_total as f64)
                            .clamp(0.0, 100.0);
                        self.cpu_usage = Some(usage);
                        push_history(&mut self.history[0], usage / 100.0);
                        changed = true;
                    }
                }
                self.cpu_ticks = Some(ticks);
            }
            Err(error) => errors.push(error),
        }
        match fs::read_to_string("/proc/meminfo")
            .map_err(|error| format!("could not read memory statistics: {error}"))
            .and_then(|contents| parse_memory_stats(&contents))
        {
            Ok(memory) => {
                changed |= self.memory != Some(memory);
                self.memory = Some(memory);
                if memory.total_mib > 0 {
                    push_history(
                        &mut self.history[1],
                        memory.used_mib as f64 / memory.total_mib as f64,
                    );
                }
            }
            Err(error) => {
                errors.push(error);
            }
        }
        while self.gpu_worker_running {
            match self.gpu_receiver.try_recv() {
                Ok(result) => match result {
                    Ok(gpu) => {
                        changed |= self.gpu != gpu;
                        self.gpu = gpu;
                        if let Some(usage) = gpu.and_then(|stats| stats.usage_percent) {
                            push_history(&mut self.history[2], usage / 100.0);
                        }
                    }
                    Err(error) => {
                        changed |= self.gpu.take().is_some();
                        errors.push(error);
                    }
                },
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.gpu_worker_running = false;
                    errors.push("GPU telemetry worker stopped unexpectedly".to_owned());
                }
            }
        }
        let error = if errors.is_empty() {
            self.last_error = None;
            None
        } else {
            let message = errors.join("; ");
            let should_report = self.last_error.as_ref() != Some(&message);
            self.last_error = Some(message.clone());
            should_report.then_some(message)
        };
        (changed, error)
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
            .ok_or_else(|| "system stats settings path is unavailable".to_owned())?;
        validate_stats_layout(self.layout)?;
        let parent = path
            .parent()
            .ok_or_else(|| format!("invalid settings path: {}", path.display()))?;
        fs::create_dir_all(parent)
            .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
        let temporary_path = path.with_extension("json.tmp");
        let serialized = serde_json::to_vec_pretty(&self.layout)
            .map_err(|error| format!("could not serialize system stats settings: {error}"))?;
        fs::write(&temporary_path, serialized)
            .map_err(|error| format!("could not write {}: {error}", temporary_path.display()))?;
        fs::rename(&temporary_path, path)
            .map_err(|error| format!("could not save {}: {error}", path.display()))
    }
}

fn validate_stats_layout(layout: QuadLayout) -> Result<(), String> {
    if !(MIN_WIDTH..=MAX_WIDTH).contains(&layout.width)
        || !(MIN_HEIGHT..=MAX_HEIGHT).contains(&layout.height)
    {
        return Err("system stats widget size is outside the supported range".to_owned());
    }
    layout.validate().map(|_| ())
}

fn normalize_stats_layout(mut layout: QuadLayout) -> Result<QuadLayout, String> {
    layout.validate()?;
    if layout.height <= DEFAULT_LAYOUT.height {
        return Ok(layout);
    }

    let scale = DEFAULT_LAYOUT.height / layout.height;
    let [top_left, top_right, bottom_right, bottom_left] = layout.corners;
    layout.corners[2] = Point {
        x: top_right.x + (bottom_right.x - top_right.x) * scale,
        y: top_right.y + (bottom_right.y - top_right.y) * scale,
    };
    layout.corners[3] = Point {
        x: top_left.x + (bottom_left.x - top_left.x) * scale,
        y: top_left.y + (bottom_left.y - top_left.y) * scale,
    };
    layout.height = DEFAULT_LAYOUT.height;
    layout.validate()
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
        .join("system-stats.json"))
}

fn parse_cpu_ticks(contents: &str) -> Result<(u64, u64), String> {
    let line = contents
        .lines()
        .find(|line| line.starts_with("cpu "))
        .ok_or_else(|| "CPU statistics do not contain the aggregate cpu row".to_owned())?;
    let values = line
        .split_whitespace()
        .skip(1)
        .map(|value| {
            value
                .parse::<u64>()
                .map_err(|error| format!("invalid CPU tick count: {error}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if values.len() < 4 {
        return Err("CPU statistics contain fewer than four tick counters".to_owned());
    }
    let total = values
        .iter()
        .try_fold(0_u64, |sum, value| sum.checked_add(*value))
        .ok_or_else(|| "CPU tick total overflowed".to_owned())?;
    let idle = values[3]
        .checked_add(values.get(4).copied().unwrap_or(0))
        .ok_or_else(|| "CPU idle tick total overflowed".to_owned())?;
    Ok((total, idle))
}

fn parse_memory_stats(contents: &str) -> Result<MemoryStats, String> {
    let mut total_kib: Option<u64> = None;
    let mut available_kib: Option<u64> = None;
    for line in contents.lines() {
        let mut fields = line.split_whitespace();
        let target = match fields.next() {
            Some("MemTotal:") => Some(&mut total_kib),
            Some("MemAvailable:") => Some(&mut available_kib),
            _ => None,
        };
        if let Some(value) = target {
            let raw = fields
                .next()
                .ok_or_else(|| "memory statistics contain a value without a number".to_owned())?;
            *value = Some(
                raw.parse::<u64>()
                    .map_err(|error| format!("invalid memory statistics value: {error}"))?,
            );
        }
    }
    let total_kib =
        total_kib.ok_or_else(|| "memory statistics have no MemTotal value".to_owned())?;
    let available_kib =
        available_kib.ok_or_else(|| "memory statistics have no MemAvailable value".to_owned())?;
    if total_kib == 0 || available_kib > total_kib {
        return Err("memory statistics contain an invalid total or available value".to_owned());
    }
    Ok(MemoryStats {
        used_mib: (total_kib - available_kib) / 1024,
        total_mib: total_kib / 1024,
    })
}

fn read_gpu_stats() -> Result<Option<GpuStats>, String> {
    let output = match Command::new("nvidia-smi")
        .args([
            "--query-gpu=utilization.gpu,memory.used,memory.total",
            "--format=csv,noheader,nounits",
        ])
        .output()
    {
        Ok(output) => output,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return read_drm_gpu_stats(),
        Err(error) => return Err(format!("could not run nvidia-smi: {error}")),
    };
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if message.is_empty() {
            format!("nvidia-smi exited with status {}", output.status)
        } else {
            format!("nvidia-smi: {message}")
        });
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout
        .lines()
        .next()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .ok_or_else(|| "nvidia-smi returned no GPU statistics".to_owned())?;
    parse_nvidia_gpu_stats(line).map(Some)
}

fn parse_nvidia_gpu_stats(line: &str) -> Result<GpuStats, String> {
    let mut fields = line.split(',').map(str::trim);
    let usage_percent = parse_gpu_percent(
        fields
            .next()
            .ok_or_else(|| "nvidia-smi omitted GPU utilization".to_owned())?,
    )?;
    let vram_used_mib = parse_gpu_memory(
        fields
            .next()
            .ok_or_else(|| "nvidia-smi omitted used GPU memory".to_owned())?,
    )?;
    let vram_total_mib = parse_gpu_memory(
        fields
            .next()
            .ok_or_else(|| "nvidia-smi omitted total GPU memory".to_owned())?,
    )?;
    Ok(GpuStats {
        usage_percent: Some(usage_percent),
        vram_used_mib: Some(vram_used_mib),
        vram_total_mib: Some(vram_total_mib),
    })
}

fn parse_gpu_percent(value: &str) -> Result<f64, String> {
    let percent = value
        .parse::<f64>()
        .map_err(|error| format!("invalid GPU utilization: {error}"))?;
    if !percent.is_finite() || !(0.0..=100.0).contains(&percent) {
        return Err("GPU utilization is outside 0-100 percent".to_owned());
    }
    Ok(percent)
}

fn parse_gpu_memory(value: &str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .map_err(|error| format!("invalid GPU memory value: {error}"))
}

fn read_drm_gpu_stats() -> Result<Option<GpuStats>, String> {
    let entries = match fs::read_dir("/sys/class/drm") {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("could not inspect DRM GPU telemetry: {error}")),
    };
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("could not inspect DRM GPU telemetry entry: {error}"))?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Some(number) = name.strip_prefix("card") else {
            continue;
        };
        if number.is_empty() || !number.chars().all(|character| character.is_ascii_digit()) {
            continue;
        }
        let device = entry.path().join("device");
        let Some(usage_percent) = read_optional_gpu_percent(&device.join("gpu_busy_percent"))?
        else {
            continue;
        };
        let vram_used_mib = read_optional_gpu_memory(&device.join("mem_info_vram_used"))?
            .map(|bytes| bytes / 1_048_576);
        let vram_total_mib = read_optional_gpu_memory(&device.join("mem_info_vram_total"))?
            .map(|bytes| bytes / 1_048_576);
        return Ok(Some(GpuStats {
            usage_percent: Some(usage_percent),
            vram_used_mib,
            vram_total_mib,
        }));
    }
    Ok(None)
}

fn read_optional_gpu_percent(path: &std::path::Path) -> Result<Option<f64>, String> {
    match fs::read_to_string(path) {
        Ok(contents) => parse_gpu_percent(contents.trim()).map(Some),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("could not read {}: {error}", path.display())),
    }
}

fn read_optional_gpu_memory(path: &std::path::Path) -> Result<Option<u64>, String> {
    match fs::read_to_string(path) {
        Ok(contents) => contents
            .trim()
            .parse::<u64>()
            .map(Some)
            .map_err(|error| format!("invalid GPU memory value in {}: {error}", path.display())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("could not read {}: {error}", path.display())),
    }
}

fn push_history(history: &mut Vec<f64>, value: f64) {
    history.push(value.clamp(0.0, 1.0));
    if history.len() > HISTORY_LENGTH {
        history.remove(0);
    }
}

fn card_rects(width: f64, height: f64) -> [CardRect; 3] {
    let gap = 9.0;
    let margin = 14.0;
    let card_width = (width - margin * 2.0 - gap * 2.0) / 3.0;
    let y = 47.0;
    let card_height = height - y - 18.0;
    std::array::from_fn(|index| CardRect {
        x: margin + index as f64 * (card_width + gap),
        y,
        width: card_width,
        height: card_height,
    })
}

#[derive(Clone, Copy)]
struct CardRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl CardRect {
    fn contains(self, x: f64, y: f64) -> bool {
        x >= self.x && y >= self.y && x <= self.x + self.width && y <= self.y + self.height
    }
}

fn card_at(width: f64, height: f64, x: f64, y: f64) -> Option<usize> {
    card_rects(width, height)
        .iter()
        .position(|rect| rect.contains(x, y))
}

unsafe fn draw_stats_contents(widget: &SystemStatsWidget, cr: *mut std::ffi::c_void) {
    let metric_colors = [
        (0.26, 1.0, 1.0, 1.0),
        (0.52, 1.0, 0.42, 1.0),
        (1.0, 0.55, 0.28, 1.0),
    ];
    let white = (0.95, 0.99, 1.0, 1.0);
    draw_readable_text(
        cr,
        "FLOWORK  /  SYSTEM",
        16.0,
        30.0,
        14.0,
        (0.42, 1.0, 1.0, 1.0),
        true,
    );
    draw_readable_text(
        cr,
        "LIVE TELEMETRY",
        widget.layout.width - 122.0,
        30.0,
        11.0,
        (0.6, 1.0, 0.72, 1.0),
        true,
    );
    let cards = card_rects(widget.layout.width, widget.layout.height);
    for (index, rect) in cards.iter().enumerate() {
        let hovered = widget.hovered == Some(Control::Card(index));
        cairo_rectangle(cr, rect.x, rect.y, rect.width, rect.height);
        cairo_set_line_width(cr, if hovered { 1.5 } else { 1.0 });
        cairo_set_source_rgba(cr, 0.35, 0.82, 0.98, if hovered { 0.85 } else { 0.24 });
        cairo_stroke(cr);
        if hovered {
            cairo_rectangle(cr, rect.x, rect.y, rect.width, rect.height);
            cairo_set_source_rgba(cr, 0.22, 0.68, 0.9, 0.07);
            cairo_fill(cr);
        }
        let (name, value, ratio, detail, history) = match index {
            0 => (
                "CPU",
                widget
                    .cpu_usage
                    .map(|usage| format!("{usage:.0}%"))
                    .unwrap_or_else(|| "--".to_owned()),
                widget.cpu_usage.map(|usage| usage / 100.0),
                "PROCESSOR LOAD".to_owned(),
                &widget.history[0],
            ),
            1 => {
                let memory = widget.memory;
                let percent = memory.and_then(|stats| {
                    (stats.total_mib > 0)
                        .then_some(stats.used_mib as f64 * 100.0 / stats.total_mib as f64)
                });
                let detail = memory
                    .map(|stats| {
                        format!(
                            "{} / {} GiB",
                            stats.used_mib as f64 / 1024.0,
                            stats.total_mib as f64 / 1024.0
                        )
                    })
                    .unwrap_or_else(|| "MEMORY USAGE".to_owned());
                (
                    "RAM",
                    percent
                        .map(|usage| format!("{usage:.0}%"))
                        .unwrap_or_else(|| "--".to_owned()),
                    percent.map(|usage| usage / 100.0),
                    detail,
                    &widget.history[1],
                )
            }
            _ => {
                let gpu = widget.gpu;
                let detail = gpu
                    .and_then(|stats| stats.vram_used_mib.zip(stats.vram_total_mib))
                    .map(|(used, total)| {
                        format!(
                            "{:.1} / {:.1} GiB VRAM",
                            used as f64 / 1024.0,
                            total as f64 / 1024.0
                        )
                    })
                    .unwrap_or_else(|| "GPU LOAD".to_owned());
                (
                    "GPU",
                    gpu.and_then(|stats| stats.usage_percent)
                        .map(|usage| format!("{usage:.0}%"))
                        .unwrap_or_else(|| "N/A".to_owned()),
                    gpu.and_then(|stats| stats.usage_percent.map(|usage| usage / 100.0)),
                    detail,
                    &widget.history[2],
                )
            }
        };
        let color = metric_colors[index];
        draw_readable_text(cr, name, rect.x + 10.0, rect.y + 22.0, 12.0, color, true);
        draw_readable_text(cr, &value, rect.x + 10.0, rect.y + 59.0, 27.0, color, true);
        let bar_x = rect.x + 10.0;
        let bar_y = rect.y + 72.0;
        let bar_width = rect.width - 20.0;
        cairo_rectangle(cr, bar_x, bar_y, bar_width, 3.0);
        cairo_set_source_rgba(cr, 0.8, 0.91, 0.97, 0.18);
        cairo_fill(cr);
        if let Some(ratio) = ratio {
            cairo_rectangle(cr, bar_x, bar_y, bar_width * ratio.clamp(0.0, 1.0), 3.0);
            cairo_set_source_rgba(cr, color.0, color.1, color.2, 0.98);
            cairo_fill(cr);
        }
        draw_sparkline(cr, *rect, history, hovered, color);
        draw_readable_text(
            cr,
            &detail,
            rect.x + 10.0,
            rect.y + rect.height - 10.0,
            9.0,
            white,
            false,
        );
    }
}

unsafe fn draw_sparkline(
    cr: *mut std::ffi::c_void,
    rect: CardRect,
    values: &[f64],
    hovered: bool,
    color: (f64, f64, f64, f64),
) {
    if values.is_empty() {
        return;
    }
    let x = rect.x + 10.0;
    let y = rect.y + 97.0;
    let width = rect.width - 20.0;
    let height = 18.0;
    cairo_new_path(cr);
    for (index, value) in values.iter().enumerate() {
        let point_x = if values.len() == 1 {
            x + width
        } else {
            x + width * index as f64 / (values.len() - 1) as f64
        };
        let point_y = y + height * (1.0 - value.clamp(0.0, 1.0));
        if index == 0 {
            cairo_move_to(cr, point_x, point_y);
        } else {
            cairo_line_to(cr, point_x, point_y);
        }
    }
    cairo_set_line_width(cr, if hovered { 1.6 } else { 1.0 });
    cairo_set_source_rgba(
        cr,
        color.0,
        color.1,
        color.2,
        if hovered { 1.0 } else { 0.72 },
    );
    cairo_stroke(cr);
}

#[cfg(test)]
mod tests {
    use super::{
        normalize_stats_layout, parse_cpu_ticks, parse_memory_stats, parse_nvidia_gpu_stats,
        validate_stats_layout, MemoryStats, SystemStatsWidget, DEFAULT_LAYOUT,
    };
    use crate::widget_geometry::{Point, QuadLayout};
    use std::fs;
    use std::sync::mpsc;

    fn test_widget(config_path: std::path::PathBuf) -> SystemStatsWidget {
        let (_, gpu_receiver) = mpsc::channel();
        SystemStatsWidget::empty(DEFAULT_LAYOUT, Some(config_path), gpu_receiver, false)
    }

    #[test]
    fn parses_cpu_aggregate_and_includes_iowait_in_idle_ticks() {
        assert_eq!(
            parse_cpu_ticks("cpu  10 2 3 40 5 1 1 0\ncpu0 1 0 1 10 0 0 0 0\n")
                .expect("valid aggregate CPU counters"),
            (62, 45)
        );
    }

    #[test]
    fn rejects_missing_or_malformed_cpu_counters() {
        assert!(parse_cpu_ticks("cpu0 1 2 3 4\n").is_err());
        assert!(parse_cpu_ticks("cpu 1 2 bad 4\n").is_err());
    }

    #[test]
    fn parses_memory_used_from_total_and_available() {
        assert_eq!(
            parse_memory_stats("MemTotal: 1048576 kB\nMemAvailable: 524288 kB\n")
                .expect("valid memory values"),
            MemoryStats {
                used_mib: 512,
                total_mib: 1024,
            }
        );
    }

    #[test]
    fn rejects_incomplete_or_malformed_memory_statistics() {
        assert!(parse_memory_stats("MemTotal: 1048576 kB\n").is_err());
        assert!(parse_memory_stats("MemTotal: bad kB\nMemAvailable: 1 kB\n").is_err());
    }

    #[test]
    fn reports_unavailable_or_malformed_gpu_telemetry_without_fake_values() {
        assert!(parse_nvidia_gpu_stats("N/A, N/A, N/A").is_err());
        let stats = parse_nvidia_gpu_stats("23, 1024, 8192").expect("valid Nvidia data");
        assert_eq!(stats.usage_percent, Some(23.0));
        assert_eq!(stats.vram_used_mib, Some(1024));
        assert_eq!(stats.vram_total_mib, Some(8192));
    }

    #[test]
    fn combined_widget_layout_returns_to_the_stats_card_height() {
        let combined = QuadLayout {
            width: 425.0,
            height: 360.0,
            corners: [
                Point { x: 297.0, y: 396.0 },
                Point { x: 722.0, y: 396.0 },
                Point { x: 722.0, y: 756.0 },
                Point { x: 297.0, y: 756.0 },
            ],
        };
        let normalized =
            normalize_stats_layout(combined).expect("combined layout normalizes safely");
        assert_eq!(normalized.height, DEFAULT_LAYOUT.height);
        assert_eq!(normalized.corners[0], combined.corners[0]);
        assert_eq!(normalized.corners[1], combined.corners[1]);
        assert_eq!(normalized.corners[2].y, 610.0);
        assert!(validate_stats_layout(normalized).is_ok());
    }

    #[test]
    fn stats_widget_has_no_edit_menu_and_drag_persists_its_position() {
        assert!(validate_stats_layout(DEFAULT_LAYOUT).is_ok());
        assert_eq!(DEFAULT_LAYOUT.input_rectangle(), (297, 396, 425, 214));
        let directory = std::env::temp_dir().join(format!(
            "flowork-system-stats-widget-test-{}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).expect("temporary settings directory");
        let config_path = directory.join("system-stats.json");
        let mut widget = test_widget(config_path.clone());
        let before = widget.layout.corners;
        let start = widget
            .layout
            .point_from_local(widget.layout.width * 0.5, widget.layout.height * 0.5);
        assert_eq!(
            widget.pointer_press(3, start.x, start.y, 2560, 1080),
            Ok((false, false))
        );
        let delta = Point { x: 100.0, y: 80.0 };
        assert_eq!(
            widget.pointer_press(1, start.x, start.y, 2560, 1080),
            Ok((true, false))
        );
        widget.pointer_motion(start.x + delta.x, start.y + delta.y, 2560, 1080);
        assert_eq!(widget.pointer_release(), Ok(true));
        for (moved, original) in widget.layout.corners.iter().zip(before) {
            assert_eq!(moved.x, original.x + delta.x);
            assert_eq!(moved.y, original.y + delta.y);
        }

        let saved: QuadLayout =
            serde_json::from_slice(&fs::read(&config_path).expect("saved widget layout"))
                .expect("valid saved layout");
        assert_eq!(saved, widget.layout);
        fs::remove_file(config_path).expect("remove temporary settings");
        fs::remove_dir(directory).expect("remove temporary directory");
    }

    #[test]
    fn dragging_stats_widget_moves_and_persists_the_whole_widget() {
        let directory = std::env::temp_dir().join(format!(
            "flowork-system-stats-move-test-{}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).expect("temporary settings directory");
        let config_path = directory.join("system-stats.json");
        let mut widget = test_widget(config_path.clone());
        let before = widget.layout.corners;
        let start = widget
            .layout
            .point_from_local(widget.layout.width * 0.5, widget.layout.height * 0.5);
        let delta = Point {
            x: 1000.0,
            y: 200.0,
        };
        assert_eq!(
            widget.pointer_press(1, start.x, start.y, 2560, 1080),
            Ok((true, false))
        );
        assert_eq!(
            widget.pointer_motion(start.x + delta.x, start.y + delta.y, 2560, 1080),
            (true, true)
        );
        assert_eq!(widget.pointer_release(), Ok(true));

        for (moved, original) in widget.layout.corners.iter().zip(before) {
            assert_eq!(moved.x, original.x + delta.x);
            assert_eq!(moved.y, original.y + delta.y);
        }
        let saved: QuadLayout =
            serde_json::from_slice(&fs::read(&config_path).expect("saved widget layout"))
                .expect("valid saved layout");
        assert_eq!(saved, widget.layout);
        fs::remove_file(config_path).expect("remove temporary settings");
        fs::remove_dir(directory).expect("remove temporary directory");
    }
}
