use crate::desktop_scene::{draw_centered_text, draw_readable_text, draw_text, viewport_transform};
use crate::ffi::*;
use crate::widget_geometry::{point_in_polygon, polygon_path, Point, QuadLayout};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::env;
use std::ffi::c_void;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::thread;
use std::time::{Duration, Instant};

const PANEL_WIDTH: f64 = 293.0;
const PANEL_HEIGHT: f64 = 156.0;
#[cfg(test)]
const WORK_DURATION: Duration = Duration::from_secs(DEFAULT_FOCUS_MINUTES as u64 * 60);
#[cfg(test)]
const BREAK_DURATION: Duration = Duration::from_secs(DEFAULT_BREAK_MINUTES as u64 * 60);
const MIN_WIDTH: f64 = 240.0;
const MAX_WIDTH: f64 = 900.0;
const MIN_HEIGHT: f64 = 110.0;
const MAX_HEIGHT: f64 = 500.0;
const DEFAULT_FOCUS_MINUTES: u16 = 25;
const DEFAULT_BREAK_MINUTES: u16 = 5;
const MIN_TIMER_MINUTES: u16 = 1;
const MAX_TIMER_MINUTES: u16 = 120;
const TICK_SOUND_PATH: &str = "/usr/share/sounds/freedesktop/stereo/bell.oga";
const ALARM_SOUND_PATH: &str = "/usr/share/sounds/freedesktop/stereo/alarm-clock-elapsed.oga";
const DEFAULT_LAYOUT: QuadLayout = QuadLayout {
    width: PANEL_WIDTH,
    height: PANEL_HEIGHT,
    corners: [
        Point {
            x: 1008.0,
            y: 390.0,
        },
        Point {
            x: 1301.0,
            y: 390.0,
        },
        Point {
            x: 1301.0,
            y: 546.0,
        },
        Point {
            x: 1008.0,
            y: 546.0,
        },
    ],
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Focus,
    Break,
}

impl Phase {
    fn duration(self, focus_minutes: u16, break_minutes: u16) -> Duration {
        match self {
            Self::Focus => Duration::from_secs(u64::from(focus_minutes) * 60),
            Self::Break => Duration::from_secs(u64::from(break_minutes) * 60),
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Focus => Self::Break,
            Self::Break => Self::Focus,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Focus => "FOCUS",
            Self::Break => "BREAK",
        }
    }

    fn color(self) -> (f64, f64, f64, f64) {
        match self {
            Self::Focus => (0.36, 0.92, 1.0, 1.0),
            Self::Break => (1.0, 0.59, 0.79, 1.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Control {
    StartPause,
    Reset,
    FocusMinus,
    FocusPlus,
    BreakMinus,
    BreakPlus,
}

#[derive(Clone, Copy, Debug)]
enum AudioCue {
    Tick,
    Alarm,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct FocusTimerSettings {
    layout: QuadLayout,
    #[serde(default = "default_focus_minutes")]
    focus_minutes: u16,
    #[serde(default = "default_break_minutes")]
    break_minutes: u16,
}

impl Default for FocusTimerSettings {
    fn default() -> Self {
        Self {
            layout: DEFAULT_LAYOUT,
            focus_minutes: DEFAULT_FOCUS_MINUTES,
            break_minutes: DEFAULT_BREAK_MINUTES,
        }
    }
}

pub(crate) struct FocusTimerWidget {
    layout: QuadLayout,
    config_path: Option<PathBuf>,
    pressed_control: Option<Control>,
    hovered_control: Option<Control>,
    phase: Phase,
    focus_minutes: u16,
    break_minutes: u16,
    remaining: Duration,
    running: bool,
    last_tick: Option<Instant>,
    completed_sessions: u32,
    sound_sender: Option<SyncSender<AudioCue>>,
    sound_error_reported: bool,
}

impl FocusTimerWidget {
    pub(crate) fn new() -> Result<Self, String> {
        let config_path = config_path()?;
        let settings = match fs::read(&config_path) {
            Ok(contents) => read_settings(&contents).map_err(|error| {
                format!(
                    "could not parse focus timer settings {}: {error}",
                    config_path.display()
                )
            })?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => FocusTimerSettings::default(),
            Err(error) => {
                return Err(format!(
                    "could not read focus timer settings {}: {error}",
                    config_path.display()
                ))
            }
        };
        validate_settings(&settings)?;
        let sound_sender = optional_audio_worker();
        Ok(Self::with_settings(
            settings,
            Some(config_path),
            sound_sender,
        ))
    }

    pub(crate) fn fallback() -> Self {
        Self::with_settings(FocusTimerSettings::default(), None, optional_audio_worker())
    }

    fn with_settings(
        settings: FocusTimerSettings,
        config_path: Option<PathBuf>,
        sound_sender: Option<SyncSender<AudioCue>>,
    ) -> Self {
        Self {
            layout: settings.layout,
            config_path,
            pressed_control: None,
            hovered_control: None,
            phase: Phase::Focus,
            focus_minutes: settings.focus_minutes,
            break_minutes: settings.break_minutes,
            remaining: Duration::from_secs(u64::from(settings.focus_minutes) * 60),
            running: false,
            last_tick: None,
            completed_sessions: 0,
            sound_sender,
            sound_error_reported: false,
        }
    }

    #[cfg(test)]
    fn with_layout(layout: QuadLayout, config_path: Option<PathBuf>) -> Self {
        Self::with_settings(
            FocusTimerSettings {
                layout,
                ..FocusTimerSettings::default()
            },
            config_path,
            None,
        )
    }

    pub(crate) fn input_rectangle(&self) -> (i32, i32, i32, i32) {
        self.layout.input_rectangle()
    }

    pub(crate) fn screen_bounds(&self, screen_w: i32, screen_h: i32) -> (f64, f64, f64, f64) {
        let transform = viewport_transform(screen_w, screen_h);
        self.layout.corners.iter().fold(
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

    pub(crate) unsafe fn draw(&self, cr: *mut c_void, screen_w: i32, screen_h: i32) {
        cairo_save(cr);
        viewport_transform(screen_w, screen_h).apply(cr);
        cairo_save(cr);
        polygon_path(cr, self.layout.corners);
        cairo_clip(cr);
        cairo_transform(cr, &self.layout.content_transform());

        draw_readable_text(
            cr,
            "FOCUS TIMER",
            14.0,
            23.0,
            13.0,
            (0.5, 0.96, 1.0, 1.0),
            true,
        );
        draw_text(
            cr,
            &format!(
                "{} · SESSION {:02}",
                self.phase.label(),
                self.completed_sessions + 1
            ),
            15.0,
            39.0,
            8.5,
            self.phase.color(),
            true,
        );
        draw_text(cr, "FOCUS", 14.0, 59.0, 7.5, (0.28, 0.92, 1.0, 1.0), true);
        draw_button(
            cr,
            51.0,
            45.0,
            18.0,
            18.0,
            "-",
            (0.28, 0.92, 1.0, 1.0),
            self.hovered_control == Some(Control::FocusMinus)
                || self.pressed_control == Some(Control::FocusMinus),
        );
        draw_centered_text(
            cr,
            &format!("{}m", self.focus_minutes),
            83.0,
            59.0,
            8.5,
            (0.65, 0.95, 1.0, 1.0),
            true,
        );
        draw_button(
            cr,
            105.0,
            45.0,
            18.0,
            18.0,
            "+",
            (0.28, 0.92, 1.0, 1.0),
            self.hovered_control == Some(Control::FocusPlus)
                || self.pressed_control == Some(Control::FocusPlus),
        );
        draw_text(cr, "BREAK", 147.0, 59.0, 7.5, (1.0, 0.59, 0.79, 1.0), true);
        draw_button(
            cr,
            190.0,
            45.0,
            18.0,
            18.0,
            "-",
            (1.0, 0.59, 0.79, 1.0),
            self.hovered_control == Some(Control::BreakMinus)
                || self.pressed_control == Some(Control::BreakMinus),
        );
        draw_centered_text(
            cr,
            &format!("{}m", self.break_minutes),
            222.0,
            59.0,
            8.5,
            (1.0, 0.8, 0.89, 1.0),
            true,
        );
        draw_button(
            cr,
            245.0,
            45.0,
            18.0,
            18.0,
            "+",
            (1.0, 0.59, 0.79, 1.0),
            self.hovered_control == Some(Control::BreakPlus)
                || self.pressed_control == Some(Control::BreakPlus),
        );

        let minutes = self.remaining.as_secs() / 60;
        let seconds = self.remaining.as_secs() % 60;
        draw_centered_text(
            cr,
            &format!("{minutes:02}"),
            self.layout.width * 0.34,
            90.0,
            31.0,
            (0.28, 0.92, 1.0, 1.0),
            true,
        );
        draw_centered_text(
            cr,
            ":",
            self.layout.width * 0.5,
            90.0,
            31.0,
            (0.96, 0.99, 1.0, 1.0),
            true,
        );
        draw_centered_text(
            cr,
            &format!("{seconds:02}"),
            self.layout.width * 0.66,
            90.0,
            31.0,
            (1.0, 0.78, 0.32, 1.0),
            true,
        );

        let progress_left = 16.0;
        let progress_width = self.layout.width - 32.0;
        let progress_y = 99.0;
        let elapsed_fraction = (1.0
            - self.remaining.as_secs_f64()
                / self
                    .phase
                    .duration(self.focus_minutes, self.break_minutes)
                    .as_secs_f64())
        .clamp(0.0, 1.0);
        cairo_set_line_width(cr, 2.0);
        cairo_move_to(cr, progress_left, progress_y);
        cairo_line_to(cr, progress_left + progress_width, progress_y);
        cairo_set_source_rgba(cr, 0.78, 0.91, 1.0, 0.3);
        cairo_stroke(cr);
        if elapsed_fraction > 0.0 {
            cairo_move_to(cr, progress_left, progress_y);
            cairo_line_to(
                cr,
                progress_left + progress_width * elapsed_fraction,
                progress_y,
            );
            let color = self.phase.color();
            cairo_set_source_rgba(cr, color.0, color.1, color.2, 0.95);
            cairo_stroke(cr);
        }

        draw_button(
            cr,
            18.0,
            117.0,
            148.0,
            27.0,
            if self.running { "PAUSE" } else { "START" },
            if self.running {
                (1.0, 0.34, 0.42, 1.0)
            } else {
                (0.32, 1.0, 0.55, 1.0)
            },
            self.hovered_control == Some(Control::StartPause)
                || self.pressed_control == Some(Control::StartPause),
        );
        draw_button(
            cr,
            174.0,
            117.0,
            self.layout.width - 192.0,
            27.0,
            "RESET",
            (1.0, 0.69, 0.28, 1.0),
            self.hovered_control == Some(Control::Reset)
                || self.pressed_control == Some(Control::Reset),
        );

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
        if !point_in_polygon(self.layout.corners, point) {
            return Ok((false, false));
        }
        if let Some(control) = self
            .layout
            .local_point(point)
            .and_then(|(local_x, local_y)| control_at(local_x, local_y))
        {
            self.pressed_control = Some(control);
            self.hovered_control = Some(control);
            return Ok((true, false));
        }
        Ok((false, false))
    }

    pub(crate) fn pointer_motion(
        &mut self,
        x: f64,
        y: f64,
        screen_w: i32,
        screen_h: i32,
    ) -> (bool, bool) {
        let pointer = self.logical_point(x, y, screen_w, screen_h);
        let next_hover = point_in_polygon(self.layout.corners, pointer)
            .then(|| self.layout.local_point(pointer))
            .flatten()
            .and_then(|(local_x, local_y)| control_at(local_x, local_y));
        let hover_changed = self.hovered_control != next_hover;
        self.hovered_control = next_hover;
        (hover_changed, false)
    }

    pub(crate) fn pointer_leave(&mut self) -> bool {
        self.hovered_control.take().is_some()
    }

    pub(crate) fn pointer_release(&mut self) -> Result<bool, String> {
        if let Some(control) = self.pressed_control.take() {
            match control {
                Control::StartPause => self.toggle_running(Instant::now()),
                Control::Reset => self.reset(),
                Control::FocusMinus => self.adjust_minutes(Phase::Focus, -1)?,
                Control::FocusPlus => self.adjust_minutes(Phase::Focus, 1)?,
                Control::BreakMinus => self.adjust_minutes(Phase::Break, -1)?,
                Control::BreakPlus => self.adjust_minutes(Phase::Break, 1)?,
            }
            return Ok(true);
        }
        Ok(false)
    }

    pub(crate) fn refresh(&mut self) -> bool {
        self.refresh_at(Instant::now())
    }

    fn refresh_at(&mut self, now: Instant) -> bool {
        if !self.running {
            return false;
        }
        let Some(last_tick) = self.last_tick else {
            self.last_tick = Some(now);
            return false;
        };
        let elapsed = now.duration_since(last_tick);
        if elapsed >= self.remaining {
            self.phase = self.phase.next();
            self.remaining = self.phase.duration(self.focus_minutes, self.break_minutes);
            self.running = false;
            self.last_tick = None;
            self.play_sound(AudioCue::Alarm);
            if self.phase == Phase::Break {
                self.completed_sessions = self.completed_sessions.saturating_add(1);
            }
            return true;
        }
        let previous_second = self.remaining.as_secs();
        self.remaining -= elapsed;
        self.last_tick = Some(now);
        let ticked = previous_second != self.remaining.as_secs();
        if ticked {
            self.play_sound(AudioCue::Tick);
        }
        ticked
    }

    fn toggle_running(&mut self, now: Instant) {
        if self.running {
            self.refresh_at(now);
            if self.running {
                self.running = false;
                self.last_tick = None;
            }
        } else {
            self.running = true;
            self.last_tick = Some(now);
        }
    }

    fn reset(&mut self) {
        self.remaining = self.phase.duration(self.focus_minutes, self.break_minutes);
        self.running = false;
        self.last_tick = None;
    }

    fn logical_point(&self, x: f64, y: f64, screen_w: i32, screen_h: i32) -> Point {
        let transform = viewport_transform(screen_w, screen_h);
        Point {
            x: (x - transform.offset_x) / transform.scale,
            y: (y - transform.offset_y) / transform.scale,
        }
    }

    fn adjust_minutes(&mut self, phase: Phase, delta: i16) -> Result<(), String> {
        let minutes = match phase {
            Phase::Focus => &mut self.focus_minutes,
            Phase::Break => &mut self.break_minutes,
        };
        let next_minutes = (i32::from(*minutes) + i32::from(delta))
            .clamp(i32::from(MIN_TIMER_MINUTES), i32::from(MAX_TIMER_MINUTES))
            as u16;
        if *minutes == next_minutes {
            return Ok(());
        }
        *minutes = next_minutes;
        if self.phase == phase {
            self.remaining = self.phase.duration(self.focus_minutes, self.break_minutes);
            self.running = false;
            self.last_tick = None;
        }
        self.save_settings()
    }

    fn play_sound(&mut self, cue: AudioCue) {
        let result = self
            .sound_sender
            .as_ref()
            .map(|sender| sender.try_send(cue));
        if let Some(Err(error)) = result {
            if !self.sound_error_reported {
                let reason = match error {
                    TrySendError::Full(_) => "audio queue is full",
                    TrySendError::Disconnected(_) => "audio player is unavailable",
                };
                eprintln!("Focus timer sound could not be played: {reason}");
                self.sound_error_reported = true;
            }
        }
    }

    fn save_settings(&self) -> Result<(), String> {
        let path = self
            .config_path
            .as_ref()
            .ok_or_else(|| "focus timer settings path is unavailable".to_owned())?;
        validate_settings(&self.settings())?;
        let parent = path
            .parent()
            .ok_or_else(|| format!("invalid settings path: {}", path.display()))?;
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "could not create focus timer settings directory {}: {error}",
                parent.display()
            )
        })?;
        let contents = serde_json::to_vec_pretty(&self.settings())
            .map_err(|error| format!("could not serialize focus timer settings: {error}"))?;
        fs::write(path, contents).map_err(|error| {
            format!(
                "could not save focus timer settings {}: {error}",
                path.display()
            )
        })
    }

    fn settings(&self) -> FocusTimerSettings {
        FocusTimerSettings {
            layout: self.layout,
            focus_minutes: self.focus_minutes,
            break_minutes: self.break_minutes,
        }
    }
}

fn draw_button(
    cr: *mut c_void,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    label: &str,
    color: (f64, f64, f64, f64),
    hovered: bool,
) {
    unsafe {
        if hovered {
            cairo_rectangle(cr, x, y, width, height);
            cairo_set_source_rgba(cr, color.0, color.1, color.2, 0.26);
            cairo_fill(cr);
        }
        cairo_set_line_width(cr, 4.0);
        cairo_rectangle(cr, x, y, width, height);
        cairo_set_source_rgba(cr, color.0, color.1, color.2, 0.22);
        cairo_stroke(cr);
        cairo_set_line_width(cr, 1.0);
        cairo_rectangle(cr, x, y, width, height);
        cairo_set_source_rgba(cr, color.0, color.1, color.2, 0.95);
        cairo_stroke(cr);
        draw_centered_text(
            cr,
            label,
            x + width * 0.5,
            y + height * 0.67,
            10.0,
            color,
            true,
        );
    }
}

fn control_at(x: f64, y: f64) -> Option<Control> {
    if (51.0..=69.0).contains(&x) && (45.0..=63.0).contains(&y) {
        Some(Control::FocusMinus)
    } else if (105.0..=123.0).contains(&x) && (45.0..=63.0).contains(&y) {
        Some(Control::FocusPlus)
    } else if (190.0..=208.0).contains(&x) && (45.0..=63.0).contains(&y) {
        Some(Control::BreakMinus)
    } else if (245.0..=263.0).contains(&x) && (45.0..=63.0).contains(&y) {
        Some(Control::BreakPlus)
    } else if (18.0..=166.0).contains(&x) && (117.0..=144.0).contains(&y) {
        Some(Control::StartPause)
    } else if (174.0..=PANEL_WIDTH - 18.0).contains(&x) && (117.0..=144.0).contains(&y) {
        Some(Control::Reset)
    } else {
        None
    }
}

fn validate_layout(layout: QuadLayout) -> Result<(), String> {
    layout.validate()?;
    if !(MIN_WIDTH..=MAX_WIDTH).contains(&layout.width)
        || !(MIN_HEIGHT..=MAX_HEIGHT).contains(&layout.height)
    {
        return Err("focus timer widget layout is outside the supported size".to_owned());
    }
    Ok(())
}

fn read_settings(contents: &[u8]) -> Result<FocusTimerSettings, serde_json::Error> {
    let value = serde_json::from_slice::<Value>(contents)?;
    if value.get("layout").is_some() {
        serde_json::from_value(value)
    } else {
        let layout = serde_json::from_value(value)?;
        Ok(FocusTimerSettings {
            layout,
            ..FocusTimerSettings::default()
        })
    }
}

fn validate_settings(settings: &FocusTimerSettings) -> Result<(), String> {
    validate_layout(settings.layout)?;
    for (label, minutes) in [
        ("focus", settings.focus_minutes),
        ("break", settings.break_minutes),
    ] {
        if !(MIN_TIMER_MINUTES..=MAX_TIMER_MINUTES).contains(&minutes) {
            return Err(format!(
                "focus timer {label} duration must be between {MIN_TIMER_MINUTES} and {MAX_TIMER_MINUTES} minutes"
            ));
        }
    }
    Ok(())
}

fn default_focus_minutes() -> u16 {
    DEFAULT_FOCUS_MINUTES
}

fn default_break_minutes() -> u16 {
    DEFAULT_BREAK_MINUTES
}

fn optional_audio_worker() -> Option<SyncSender<AudioCue>> {
    let (sender, receiver) = mpsc::sync_channel::<AudioCue>(4);
    let worker = thread::Builder::new()
        .name("flowork-focus-timer-audio".to_owned())
        .spawn(move || {
            for cue in receiver {
                let sound_path = match cue {
                    AudioCue::Tick => TICK_SOUND_PATH,
                    AudioCue::Alarm => ALARM_SOUND_PATH,
                };
                match Command::new("paplay").arg(sound_path).status() {
                    Ok(status) if status.success() => {}
                    Ok(status) => {
                        eprintln!("Focus timer sound player exited with {status} for {sound_path}");
                        break;
                    }
                    Err(error) => {
                        eprintln!(
                            "Could not play focus timer sound {sound_path} with paplay: {error}"
                        );
                        break;
                    }
                }
            }
        });
    match worker {
        Ok(_) => Some(sender),
        Err(error) => {
            eprintln!("Could not start focus timer sound worker: {error}");
            None
        }
    }
}

fn config_path() -> Result<PathBuf, String> {
    let config_home = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .ok_or_else(|| "could not determine focus timer settings directory".to_owned())?;
    Ok(config_home.join("flowork").join("focus-timer-widget.json"))
}

#[cfg(test)]
mod tests {
    use super::{
        AudioCue, Control, FocusTimerSettings, FocusTimerWidget, Phase, BREAK_DURATION,
        DEFAULT_LAYOUT, MAX_TIMER_MINUTES, MIN_TIMER_MINUTES, WORK_DURATION,
    };
    use std::sync::mpsc;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    #[test]
    fn timer_starts_pauses_and_resets() {
        let now = Instant::now();
        let mut widget = FocusTimerWidget::with_layout(DEFAULT_LAYOUT, None);
        widget.toggle_running(now);
        assert!(widget.running);
        assert!(widget.refresh_at(now + Duration::from_secs(3)));
        assert_eq!(widget.remaining, WORK_DURATION - Duration::from_secs(3));
        widget.toggle_running(now + Duration::from_secs(3));
        assert!(!widget.running);
        widget.remaining = Duration::from_secs(12);
        widget.reset();
        assert_eq!(widget.remaining, WORK_DURATION);
    }

    #[test]
    fn completing_focus_moves_to_a_paused_break() {
        let now = Instant::now();
        let mut widget = FocusTimerWidget::with_layout(DEFAULT_LAYOUT, None);
        widget.toggle_running(now);
        assert!(widget.refresh_at(now + WORK_DURATION));
        assert_eq!(widget.phase, Phase::Break);
        assert_eq!(widget.remaining, BREAK_DURATION);
        assert!(!widget.running);
        assert_eq!(widget.completed_sessions, 1);
    }

    #[test]
    fn timer_buttons_are_distinct_controls() {
        assert_eq!(super::control_at(80.0, 125.0), Some(Control::StartPause));
        assert_eq!(super::control_at(220.0, 125.0), Some(Control::Reset));
        assert_eq!(super::control_at(80.0, 105.0), None);
        assert_eq!(super::control_at(60.0, 54.0), Some(Control::FocusMinus));
        assert_eq!(super::control_at(114.0, 54.0), Some(Control::FocusPlus));
        assert_eq!(super::control_at(199.0, 54.0), Some(Control::BreakMinus));
        assert_eq!(super::control_at(254.0, 54.0), Some(Control::BreakPlus));
    }

    #[test]
    fn hover_highlights_controls_and_pointer_leave_clears_it() {
        let mut widget = FocusTimerWidget::with_layout(DEFAULT_LAYOUT, None);
        assert_eq!(
            widget.pointer_motion(1068.0, 444.0, 2560, 1080),
            (true, false)
        );
        assert_eq!(widget.hovered_control, Some(Control::FocusMinus));
        assert!(widget.pointer_leave());
        assert_eq!(widget.hovered_control, None);
        assert!(!widget.pointer_leave());
    }

    #[test]
    fn custom_durations_are_bounded_and_persisted() {
        let path = temp_settings_path();
        let mut widget = FocusTimerWidget::with_layout(DEFAULT_LAYOUT, Some(path.clone()));
        widget.toggle_running(Instant::now());
        assert_eq!(
            widget.pointer_press(1, 1122.0, 444.0, 2560, 1080),
            Ok((true, false))
        );
        widget.pointer_release().expect("increase focus time");
        assert_eq!(
            widget.pointer_press(1, 1207.0, 444.0, 2560, 1080),
            Ok((true, false))
        );
        widget.pointer_release().expect("decrease break time");
        assert_eq!(widget.focus_minutes, 26);
        assert_eq!(widget.break_minutes, 4);
        assert_eq!(widget.remaining, Duration::from_secs(26 * 60));
        assert!(!widget.running);

        widget.focus_minutes = MAX_TIMER_MINUTES;
        widget.break_minutes = MIN_TIMER_MINUTES;
        widget
            .adjust_minutes(Phase::Focus, 1)
            .expect("focus upper limit");
        widget
            .adjust_minutes(Phase::Break, -1)
            .expect("break lower limit");
        assert_eq!(widget.focus_minutes, MAX_TIMER_MINUTES);
        assert_eq!(widget.break_minutes, MIN_TIMER_MINUTES);

        let saved = super::read_settings(&std::fs::read(&path).expect("saved settings"))
            .expect("valid saved settings");
        assert_eq!(saved.focus_minutes, 26);
        assert_eq!(saved.break_minutes, 4);
        assert_eq!(saved.layout, DEFAULT_LAYOUT);
        std::fs::remove_file(path).expect("remove test settings");
    }

    #[test]
    fn legacy_layout_settings_keep_default_timer_durations() {
        let contents = serde_json::to_vec(&DEFAULT_LAYOUT).expect("serialize old settings");
        let settings = super::read_settings(&contents).expect("load old settings");
        assert_eq!(settings.layout, DEFAULT_LAYOUT);
        assert_eq!(settings.focus_minutes, 25);
        assert_eq!(settings.break_minutes, 5);
    }

    #[test]
    fn running_timer_emits_ticks_and_completion_alarm() {
        let (sender, receiver) = mpsc::sync_channel(4);
        let mut widget =
            FocusTimerWidget::with_settings(FocusTimerSettings::default(), None, Some(sender));
        let now = Instant::now();
        widget.toggle_running(now);
        assert!(widget.refresh_at(now + Duration::from_secs(1)));
        assert!(matches!(receiver.try_recv(), Ok(AudioCue::Tick)));

        widget.remaining = Duration::from_secs(1);
        widget.last_tick = Some(now + Duration::from_secs(1));
        assert!(widget.refresh_at(now + Duration::from_secs(2)));
        assert!(matches!(receiver.try_recv(), Ok(AudioCue::Alarm)));
        assert!(!widget.running);
    }

    #[test]
    fn start_and_reset_buttons_control_the_timer() {
        let mut widget = FocusTimerWidget::with_layout(DEFAULT_LAYOUT, None);
        assert_eq!(
            widget.pointer_press(1, 1100.0, 517.0, 2560, 1080),
            Ok((true, false))
        );
        assert!(widget.pointer_release().expect("start timer"));
        assert!(widget.running);

        widget.remaining = Duration::from_secs(8);
        assert_eq!(
            widget.pointer_press(1, 1228.0, 517.0, 2560, 1080),
            Ok((true, false))
        );
        assert!(widget.pointer_release().expect("reset timer"));
        assert!(!widget.running);
        assert_eq!(widget.remaining, WORK_DURATION);
    }

    #[test]
    fn timer_position_is_locked_and_cannot_be_dragged_or_tilted() {
        let mut widget = FocusTimerWidget::with_layout(DEFAULT_LAYOUT, None);
        let original_layout = widget.layout;
        assert_eq!(
            widget.pointer_press(1, 1200.0, 470.0, 2560, 1080),
            Ok((false, false))
        );
        assert_eq!(
            widget.pointer_motion(1210.0, 480.0, 2560, 1080),
            (false, false)
        );
        assert_eq!(
            widget.pointer_press(
                1,
                original_layout.corners[0].x,
                original_layout.corners[0].y,
                2560,
                1080
            ),
            Ok((false, false))
        );
        assert_eq!(widget.layout, original_layout);
    }

    fn temp_settings_path() -> std::path::PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "flowork-focus-timer-{}-{unique}.json",
            std::process::id()
        ))
    }
}
