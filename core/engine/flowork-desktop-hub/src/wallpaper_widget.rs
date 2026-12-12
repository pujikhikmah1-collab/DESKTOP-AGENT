use crate::desktop_scene::{draw_centered_text, draw_text, viewport_transform};
use crate::ffi::*;
use crate::widget_geometry::{point_in_polygon, polygon_path, Point, QuadLayout};
use std::env;
use std::ffi::{c_void, CString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

const MIN_WIDTH: f64 = 860.0;
const MAX_WIDTH: f64 = 1500.0;
const MIN_HEIGHT: f64 = 120.0;
const MAX_HEIGHT: f64 = 320.0;
const ART_PANEL_WIDTH: f64 = 970.0;
const ART_PANEL_HEIGHT: f64 = 228.0;
const PREVIEW_X: f64 = 72.0;
const PREVIEW_Y: f64 = 42.0;
const PREVIEW_WIDTH: f64 = 152.0;
const PREVIEW_HEIGHT: f64 = 65.0;
const DEFAULT_CONTRAST: f64 = 0.24;
const MAX_CONTRAST: f64 = 1.0;
const CONTRAST_SLIDER_X: f64 = 721.0;
const CONTRAST_SLIDER_Y: f64 = 124.0;
const CONTRAST_SLIDER_WIDTH: f64 = 304.0;
const LEGACY_MAX_CONTRAST: f64 = 0.6;

const DEFAULT_LAYOUT: QuadLayout = QuadLayout {
    width: 1120.0,
    height: 160.0,
    corners: [
        Point { x: 55.0, y: 54.0 },
        Point { x: 1175.0, y: 54.0 },
        Point {
            x: 1175.0,
            y: 214.0,
        },
        Point { x: 55.0, y: 214.0 },
    ],
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Control {
    Previous,
    Next,
    Shuffle,
    Choose,
}

pub(crate) struct WallpaperWidget {
    layout: QuadLayout,
    wallpapers: Vec<PathBuf>,
    current_wallpaper: Option<PathBuf>,
    preview_pixbuf: Option<usize>,
    panel_surface: Option<usize>,
    contrast: f64,
    contrast_settings_path: Option<PathBuf>,
    contrast_dragging: bool,
    contrast_dirty: bool,
    pressed_control: Option<Control>,
    hovered_control: Option<Control>,
}

impl WallpaperWidget {
    pub(crate) fn new() -> Result<Self, String> {
        let settings_path = config_path()?;
        let layout = read_layout(&settings_path)?;
        let contrast_settings_path = contrast_config_path()?;
        let contrast = read_contrast(&contrast_settings_path)?;
        let wallpapers = read_wallpaper_presets(&wallpapers_directory())?;
        let current_wallpaper = read_current_wallpaper()?;
        Ok(Self::with_state(
            layout,
            wallpapers,
            current_wallpaper,
            contrast,
            Some(contrast_settings_path),
        ))
    }

    pub(crate) fn fallback() -> Self {
        let layout = match config_path().and_then(|path| read_layout(&path)) {
            Ok(layout) => layout,
            Err(error) => {
                eprintln!("Could not load wallpaper widget position: {error}");
                DEFAULT_LAYOUT
            }
        };
        let (contrast, contrast_settings_path) = match contrast_config_path() {
            Ok(path) => match read_contrast(&path) {
                Ok(contrast) => (contrast, Some(path)),
                Err(error) => {
                    eprintln!("Could not load wallpaper contrast setting: {error}");
                    (DEFAULT_CONTRAST, Some(path))
                }
            },
            Err(error) => {
                eprintln!("Could not locate wallpaper contrast setting: {error}");
                (DEFAULT_CONTRAST, None)
            }
        };
        let wallpapers = match read_wallpaper_presets(&wallpapers_directory()) {
            Ok(wallpapers) => wallpapers,
            Err(error) => {
                eprintln!("Could not list wallpaper presets: {error}");
                Vec::new()
            }
        };
        let current_wallpaper = match read_current_wallpaper() {
            Ok(wallpaper) => wallpaper,
            Err(error) => {
                eprintln!("Could not read the selected wallpaper: {error}");
                None
            }
        };
        Self::with_state(
            layout,
            wallpapers,
            current_wallpaper,
            contrast,
            contrast_settings_path,
        )
    }

    fn with_state(
        layout: QuadLayout,
        wallpapers: Vec<PathBuf>,
        current_wallpaper: Option<PathBuf>,
        contrast: f64,
        contrast_settings_path: Option<PathBuf>,
    ) -> Self {
        let mut widget = Self {
            layout,
            wallpapers,
            current_wallpaper: None,
            preview_pixbuf: None,
            panel_surface: load_wallpaper_art("widgets/pasin-wallpaper-panel.png"),
            contrast,
            contrast_settings_path,
            contrast_dragging: false,
            contrast_dirty: false,
            pressed_control: None,
            hovered_control: None,
        };
        widget.set_current_wallpaper(current_wallpaper);
        widget
    }

    pub(crate) fn input_rectangle(&self) -> (i32, i32, i32, i32) {
        self.layout.input_rectangle()
    }

    pub(crate) unsafe fn draw_wallpaper_tint(&self, cr: *mut c_void) {
        if self.contrast > 0.0 {
            cairo_save(cr);
            cairo_set_source_rgba(cr, 0.11, 0.075, 0.34, self.contrast);
            cairo_paint(cr);
            cairo_restore(cr);
        }
    }

    pub(crate) unsafe fn draw(&self, cr: *mut c_void, screen_w: i32, screen_h: i32) {
        cairo_save(cr);
        viewport_transform(screen_w, screen_h).apply(cr);
        cairo_save(cr);
        polygon_path(cr, self.layout.corners);
        cairo_clip(cr);
        cairo_transform(cr, &self.layout.content_transform());

        if let Some(panel) = self.panel_surface {
            draw_preview(cr, self.preview_pixbuf);
            draw_scaled_surface(
                cr,
                panel,
                0.0,
                0.0,
                self.layout.width,
                self.layout.height,
                ART_PANEL_WIDTH,
                ART_PANEL_HEIGHT,
            );
            for control in [
                Control::Previous,
                Control::Next,
                Control::Shuffle,
                Control::Choose,
            ] {
                if self.hovered_control == Some(control) || self.pressed_control == Some(control) {
                    draw_control_highlight(
                        cr,
                        control_bounds(control, self.layout.width, self.layout.height),
                    );
                }
            }
            draw_contrast_slider(
                cr,
                self.contrast,
                self.contrast_dragging,
                self.layout.width,
                self.layout.height,
            );
            draw_text(
                cr,
                &format!("{:.0}%", self.contrast * 100.0),
                CONTRAST_SLIDER_X + CONTRAST_SLIDER_WIDTH + 12.0,
                CONTRAST_SLIDER_Y + 4.0,
                9.0,
                (0.84, 0.9, 1.0, 0.98),
                true,
            );
        } else {
            draw_preview(cr, self.preview_pixbuf);
            draw_text(
                cr,
                "WALLPAPER",
                220.0,
                40.0,
                15.0,
                (0.32, 0.94, 1.0, 0.98),
                true,
            );
            for control in [
                Control::Previous,
                Control::Next,
                Control::Shuffle,
                Control::Choose,
            ] {
                let (x, y, width, height, label) =
                    control_bounds(control, self.layout.width, self.layout.height);
                draw_button(
                    cr,
                    x,
                    y,
                    width,
                    height,
                    label,
                    self.hovered_control == Some(control) || self.pressed_control == Some(control),
                );
            }

            draw_text(
                cr,
                "GLASS SHIELD",
                220.0,
                126.0,
                9.0,
                (0.72, 0.58, 0.9, 0.94),
                true,
            );
            draw_contrast_slider(
                cr,
                self.contrast,
                self.contrast_dragging,
                self.layout.width,
                self.layout.height,
            );
            draw_text(
                cr,
                &format!("{:.0}%", self.contrast * 100.0),
                CONTRAST_SLIDER_X + CONTRAST_SLIDER_WIDTH + 12.0,
                CONTRAST_SLIDER_Y + 4.0,
                9.0,
                (0.84, 0.75, 0.96, 0.94),
                true,
            );
        }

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
        let pointer = logical_point(x, y, screen_w, screen_h);
        if !point_in_polygon(self.layout.corners, pointer) {
            return Ok((false, false));
        }
        let Some((local_x, local_y)) = self.layout.local_point(pointer) else {
            return Ok((false, false));
        };
        if let Some(control) = control_at(local_x, local_y, self.layout.width, self.layout.height) {
            self.pressed_control = Some(control);
            self.hovered_control = Some(control);
            return Ok((true, false));
        }
        if contrast_slider_contains(local_x, local_y, self.layout.width, self.layout.height) {
            self.contrast_dragging = true;
            self.contrast_dirty = false;
            self.update_contrast(local_x, self.layout.width);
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
        let pointer = logical_point(x, y, screen_w, screen_h);
        if self.contrast_dragging {
            let Some((local_x, _)) = self.layout.local_point(pointer) else {
                return (false, false);
            };
            return (self.update_contrast(local_x, self.layout.width), false);
        }
        let next_hovered = point_in_polygon(self.layout.corners, pointer)
            .then(|| self.layout.local_point(pointer))
            .flatten()
            .and_then(|(local_x, local_y)| {
                control_at(local_x, local_y, self.layout.width, self.layout.height)
            });
        let changed = self.hovered_control != next_hovered;
        self.hovered_control = next_hovered;
        (changed, false)
    }

    pub(crate) fn pointer_leave(&mut self) -> bool {
        self.hovered_control.take().is_some()
    }

    pub(crate) fn pointer_release(&mut self) -> Result<bool, String> {
        if self.contrast_dragging {
            self.contrast_dragging = false;
            if self.contrast_dirty {
                self.save_contrast()?;
                self.contrast_dirty = false;
            }
            return Ok(true);
        }
        if let Some(control) = self.pressed_control.take() {
            if self.hovered_control == Some(control) {
                self.activate(control)?;
            }
            return Ok(true);
        }
        Ok(false)
    }

    pub(crate) fn refresh(&mut self) -> (bool, Option<String>) {
        match read_current_wallpaper() {
            Ok(wallpaper) => {
                if self.current_wallpaper == wallpaper {
                    return (false, None);
                }
                self.set_current_wallpaper(wallpaper);
                (true, None)
            }
            Err(error) => (false, Some(error)),
        }
    }

    fn activate(&mut self, control: Control) -> Result<(), String> {
        match control {
            Control::Previous => self.select_relative(-1),
            Control::Next => self.select_relative(1),
            Control::Shuffle => self.select_random(),
            Control::Choose => self.choose_wallpaper(),
        }
    }

    fn select_relative(&mut self, delta: isize) -> Result<(), String> {
        if self.wallpapers.is_empty() {
            return Err("No built-in wallpaper presets were found".to_owned());
        }
        let len = self.wallpapers.len();
        let current = self.current_wallpaper.as_ref().and_then(|path| {
            self.wallpapers
                .iter()
                .position(|candidate| candidate == path)
        });
        let index = relative_index(current, delta, len);
        self.apply_wallpaper(self.wallpapers[index].clone())
    }

    fn select_random(&mut self) -> Result<(), String> {
        if self.wallpapers.is_empty() {
            return Err("No built-in wallpaper presets were found".to_owned());
        }
        let len = self.wallpapers.len();
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as usize;
        let current = self.current_wallpaper.as_ref().and_then(|path| {
            self.wallpapers
                .iter()
                .position(|candidate| candidate == path)
        });
        let mut index = seed % len;
        if len > 1 && current == Some(index) {
            index = (index + 1) % len;
        }
        self.apply_wallpaper(self.wallpapers[index].clone())
    }

    fn apply_wallpaper(&mut self, wallpaper: PathBuf) -> Result<(), String> {
        if !wallpaper.is_file() {
            return Err(format!("Wallpaper does not exist: {}", wallpaper.display()));
        }
        let backend = wallpaper_backend_path()?;
        let error_path = wallpaper.clone();
        thread::Builder::new()
            .name("flowork-wallpaper-apply".to_owned())
            .spawn(move || {
                let mut command = Command::new("python3");
                command.arg(backend);
                command.arg(if is_niri_session() {
                    "--niri-apply"
                } else {
                    "--apply"
                });
                match command.arg(&wallpaper).status() {
                    Ok(status) if status.success() => {}
                    Ok(status) => eprintln!(
                        "Wallpaper backend exited with {status} while applying {}",
                        wallpaper.display()
                    ),
                    Err(error) => {
                        eprintln!("Could not apply wallpaper {}: {error}", wallpaper.display())
                    }
                }
            })
            .map_err(|error| format!("could not start wallpaper apply worker: {error}"))?;
        self.set_current_wallpaper(Some(error_path));
        Ok(())
    }

    fn choose_wallpaper(&mut self) -> Result<(), String> {
        let Some(source) = choose_wallpaper_file()? else {
            return Ok(());
        };
        let wallpaper = copy_custom_wallpaper(&source)?;
        self.apply_wallpaper(wallpaper)
    }

    fn update_contrast(&mut self, local_x: f64, width: f64) -> bool {
        let slider_x = CONTRAST_SLIDER_X * width / DEFAULT_LAYOUT.width;
        let slider_width = CONTRAST_SLIDER_WIDTH * width / DEFAULT_LAYOUT.width;
        let next = ((local_x - slider_x) / slider_width).clamp(0.0, 1.0) * MAX_CONTRAST;
        if (next - self.contrast).abs() < f64::EPSILON {
            return false;
        }
        self.contrast = next;
        self.contrast_dirty = true;
        true
    }

    fn save_contrast(&self) -> Result<(), String> {
        let path = self
            .contrast_settings_path
            .as_ref()
            .ok_or_else(|| "wallpaper contrast settings path is unavailable".to_owned())?;
        let parent = path
            .parent()
            .ok_or_else(|| format!("invalid contrast settings path: {}", path.display()))?;
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "could not create wallpaper settings directory {}: {error}",
                parent.display()
            )
        })?;
        let contents = serde_json::to_vec_pretty(&self.contrast)
            .map_err(|error| format!("could not serialize wallpaper contrast: {error}"))?;
        fs::write(path, contents).map_err(|error| {
            format!(
                "could not save wallpaper contrast settings {}: {error}",
                path.display()
            )
        })
    }

    fn set_current_wallpaper(&mut self, wallpaper: Option<PathBuf>) {
        if self.current_wallpaper == wallpaper {
            return;
        }
        if let Some(pixbuf) = self.preview_pixbuf.take() {
            unsafe { g_object_unref(pixbuf as *mut c_void) };
        }
        self.preview_pixbuf = wallpaper.as_deref().and_then(load_preview);
        self.current_wallpaper = wallpaper;
    }
}

impl Drop for WallpaperWidget {
    fn drop(&mut self) {
        if let Some(pixbuf) = self.preview_pixbuf.take() {
            unsafe { g_object_unref(pixbuf as *mut c_void) };
        }
        for surface in [self.panel_surface.take()].into_iter().flatten() {
            unsafe { cairo_surface_destroy(surface as *mut c_void) };
        }
    }
}

fn validate_layout(layout: QuadLayout) -> Result<(), String> {
    layout.validate()?;
    if !(MIN_WIDTH..=MAX_WIDTH).contains(&layout.width)
        || !(MIN_HEIGHT..=MAX_HEIGHT).contains(&layout.height)
    {
        return Err("wallpaper widget layout is outside the supported size".to_owned());
    }
    Ok(())
}

fn config_path() -> Result<PathBuf, String> {
    let config_home = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .ok_or_else(|| "could not determine wallpaper widget settings directory".to_owned())?;
    Ok(config_home.join("flowork").join("wallpaper-widget.json"))
}

fn contrast_config_path() -> Result<PathBuf, String> {
    config_path().map(|path| path.with_file_name("wallpaper-widget-contrast.json"))
}

fn load_wallpaper_art(filename: &str) -> Option<usize> {
    match crate::desktop_scene::load_flowork_skin_surface(&format!("tengah-desktop/{filename}")) {
        Ok(surface) => Some(surface),
        Err(error) => {
            eprintln!("Could not load wallpaper widget artwork {filename}: {error}");
            None
        }
    }
}

fn read_contrast(path: &Path) -> Result<f64, String> {
    let contents = match fs::read(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(DEFAULT_CONTRAST),
        Err(error) => {
            return Err(format!(
                "could not read wallpaper contrast settings {}: {error}",
                path.display()
            ))
        }
    };
    let contrast: f64 = serde_json::from_slice(&contents).map_err(|error| {
        format!(
            "could not parse wallpaper contrast settings {}: {error}",
            path.display()
        )
    })?;
    if !contrast.is_finite() || !(0.0..=MAX_CONTRAST).contains(&contrast) {
        return Err(format!(
            "wallpaper contrast setting must be between 0 and {MAX_CONTRAST}"
        ));
    }
    if (contrast - LEGACY_MAX_CONTRAST).abs() <= f64::EPSILON {
        Ok(MAX_CONTRAST)
    } else {
        Ok(contrast)
    }
}

fn read_layout(path: &Path) -> Result<QuadLayout, String> {
    let layout = match fs::read(path) {
        Ok(contents) => serde_json::from_slice::<QuadLayout>(&contents).map_err(|error| {
            format!(
                "could not parse wallpaper widget settings {}: {error}",
                path.display()
            )
        })?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => DEFAULT_LAYOUT,
        Err(error) => {
            return Err(format!(
                "could not read wallpaper widget settings {}: {error}",
                path.display()
            ))
        }
    };
    validate_layout(layout)?;
    Ok(layout)
}

fn theme_directory() -> PathBuf {
    let installed = PathBuf::from("/opt/floworkos/theme");
    if installed.is_dir() {
        installed
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../theme")
    }
}

fn wallpapers_directory() -> PathBuf {
    theme_directory().join("wallpapers")
}

fn wallpaper_backend_path() -> Result<PathBuf, String> {
    let path = theme_directory().join("flowork-wallpaper-settings.py");
    path.is_file()
        .then_some(path.clone())
        .ok_or_else(|| format!("wallpaper backend is missing: {}", path.display()))
}

fn read_wallpaper_presets(directory: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(format!(
                "could not read wallpaper directory {}: {error}",
                directory.display()
            ))
        }
    };
    let mut wallpapers = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| {
            format!(
                "could not read an entry in wallpaper directory {}: {error}",
                directory.display()
            )
        })?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_ascii_uppercase();
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if name.starts_with("FLOWORK_BG_")
            && matches!(
                extension.as_str(),
                "jpg" | "jpeg" | "png" | "webp" | "gif" | "svg"
            )
            && path.is_file()
        {
            wallpapers.push(path);
        }
    }
    wallpapers.sort_by_key(|path| {
        path.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase()
    });
    Ok(wallpapers)
}

fn read_current_wallpaper() -> Result<Option<PathBuf>, String> {
    let mut config_paths = Vec::new();
    if let Some(home) = env::var_os("HOME") {
        if is_niri_session() {
            config_paths.push(PathBuf::from(&home).join(".config/niri/wallpaper.conf"));
        }
        config_paths.push(PathBuf::from(home).join(".config/flowork/wallpaper.conf"));
    }
    if let Some(config_home) = env::var_os("XDG_CONFIG_HOME") {
        let xdg_path = PathBuf::from(config_home).join("flowork/wallpaper.conf");
        if !config_paths.contains(&xdg_path) {
            config_paths.push(xdg_path);
        }
    }
    config_paths.push(theme_directory().join("current-wallpaper.path"));

    for path in config_paths {
        match read_current_path(&path) {
            Ok(Some(wallpaper)) if wallpaper.is_file() => return Ok(Some(wallpaper)),
            Ok(_) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(None)
}

fn is_niri_session() -> bool {
    env::var_os("NIRI_SOCKET").is_some()
        || env::var("XDG_CURRENT_DESKTOP")
            .map(|desktop| {
                desktop
                    .split(':')
                    .any(|entry| entry.eq_ignore_ascii_case("niri"))
            })
            .unwrap_or(false)
}

fn choose_wallpaper_file() -> Result<Option<PathBuf>, String> {
    let output = Command::new("zenity")
        .arg("--file-selection")
        .arg("--title=Choose wallpaper image")
        .arg("--file-filter=Images | *.png *.jpg *.jpeg *.webp *.gif *.svg")
        .arg("--file-filter=All files | *")
        .output()
        .map_err(|error| format!("could not open wallpaper image picker: {error}"))?;
    if output.status.code() == Some(1) {
        return Ok(None);
    }
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "wallpaper image picker failed with {}: {}",
            output.status,
            detail.trim()
        ));
    }
    let selected = String::from_utf8(output.stdout)
        .map_err(|error| format!("wallpaper image path is not valid UTF-8: {error}"))?;
    let selected = selected.trim_end_matches(|character| character == '\n' || character == '\r');
    if selected.is_empty() {
        return Err("wallpaper image picker returned an empty path".to_owned());
    }
    Ok(Some(PathBuf::from(selected)))
}

fn copy_custom_wallpaper(source: &Path) -> Result<PathBuf, String> {
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "could not determine the Pictures directory".to_owned())?;
    copy_custom_wallpaper_to(source, &home.join("Pictures"))
}

fn copy_custom_wallpaper_to(source: &Path, pictures: &Path) -> Result<PathBuf, String> {
    if !source.is_file() {
        return Err(format!(
            "wallpaper image does not exist: {}",
            source.display()
        ));
    }
    let extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default();
    if !matches!(
        extension.to_ascii_lowercase().as_str(),
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "svg"
    ) {
        return Err(format!(
            "unsupported wallpaper image format: {}",
            source.display()
        ));
    }

    fs::create_dir_all(&pictures).map_err(|error| {
        format!(
            "could not create wallpaper image directory {}: {error}",
            pictures.display()
        )
    })?;
    let source = fs::canonicalize(source)
        .map_err(|error| format!("could not resolve wallpaper image path: {error}"))?;
    let pictures = fs::canonicalize(pictures)
        .map_err(|error| format!("could not resolve Pictures directory: {error}"))?;
    if source.starts_with(&pictures) {
        return Ok(source);
    }

    let filename = source
        .file_name()
        .ok_or_else(|| "wallpaper image has no filename".to_owned())?;
    let mut destination = pictures.join(filename);
    if destination.exists() {
        let stem = source.file_stem().unwrap_or_default().to_string_lossy();
        let extension = source
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default();
        let suffix = if extension.is_empty() {
            String::new()
        } else {
            format!(".{extension}")
        };
        let mut index = 1u32;
        loop {
            let filename = format!("{stem} ({index}){suffix}");
            let candidate = pictures.join(filename);
            if !candidate.exists() {
                destination = candidate;
                break;
            }
            index = index
                .checked_add(1)
                .ok_or_else(|| "could not choose a unique wallpaper filename".to_owned())?;
        }
    }
    fs::copy(&source, &destination).map_err(|error| {
        format!(
            "could not copy wallpaper image to {}: {error}",
            destination.display()
        )
    })?;
    Ok(destination)
}

fn read_current_path(path: &Path) -> Result<Option<PathBuf>, String> {
    let contents = match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(format!(
                "could not read selected wallpaper path {}: {error}",
                path.display()
            ))
        }
    };
    let value = contents
        .lines()
        .find_map(|line| line.strip_prefix("current="))
        .or_else(|| contents.lines().next())
        .unwrap_or_default()
        .trim();
    if value.is_empty() {
        return Ok(None);
    }
    let value = value.strip_prefix("file://").unwrap_or(value);
    Ok(Some(PathBuf::from(value)))
}

fn load_preview(path: &Path) -> Option<usize> {
    let filename = match CString::new(path.to_string_lossy().as_bytes()) {
        Ok(filename) => filename,
        Err(error) => {
            eprintln!("Invalid wallpaper preview path {}: {error}", path.display());
            return None;
        }
    };
    let pixbuf = unsafe {
        gdk_pixbuf_new_from_file_at_scale(
            filename.as_ptr(),
            (PREVIEW_WIDTH * 2.0) as i32,
            (PREVIEW_HEIGHT * 2.0) as i32,
            1,
            ptr::null_mut(),
        )
    };
    if pixbuf.is_null() {
        eprintln!("Could not load wallpaper preview: {}", path.display());
        None
    } else {
        Some(pixbuf as usize)
    }
}

fn preview_cover_geometry(source_width: f64, source_height: f64) -> Option<(f64, f64, f64)> {
    if !source_width.is_finite()
        || !source_height.is_finite()
        || source_width <= 0.0
        || source_height <= 0.0
    {
        return None;
    }

    let scale = (PREVIEW_WIDTH / source_width).max(PREVIEW_HEIGHT / source_height);
    let x = PREVIEW_X + (PREVIEW_WIDTH - source_width * scale) / 2.0;
    let y = PREVIEW_Y + (PREVIEW_HEIGHT - source_height * scale) / 2.0;
    Some((scale, x, y))
}

fn control_bounds(control: Control, width: f64, height: f64) -> (f64, f64, f64, f64, &'static str) {
    let scale_x = width / ART_PANEL_WIDTH;
    let scale_y = height / ART_PANEL_HEIGHT;
    match control {
        Control::Previous => (
            494.0 * scale_x,
            105.0 * scale_y,
            40.0 * scale_x,
            43.0 * scale_y,
            "<",
        ),
        Control::Next => (
            538.0 * scale_x,
            105.0 * scale_y,
            40.0 * scale_x,
            43.0 * scale_y,
            ">",
        ),
        Control::Shuffle => (
            625.0 * scale_x,
            109.0 * scale_y,
            125.0 * scale_x,
            45.0 * scale_y,
            "SHUFFLE",
        ),
        Control::Choose => (
            817.0 * scale_x,
            115.0 * scale_y,
            120.0 * scale_x,
            42.0 * scale_y,
            "UPLOAD",
        ),
    }
}

fn contrast_slider_bounds(width: f64, height: f64) -> (f64, f64, f64) {
    let scale_x = width / DEFAULT_LAYOUT.width;
    let scale_y = height / DEFAULT_LAYOUT.height;
    (
        CONTRAST_SLIDER_X * scale_x,
        CONTRAST_SLIDER_Y * scale_y,
        CONTRAST_SLIDER_WIDTH * scale_x,
    )
}

fn contrast_slider_contains(x: f64, y: f64, width: f64, height: f64) -> bool {
    let (slider_x, slider_y, slider_width) = contrast_slider_bounds(width, height);
    let scale_y = height / DEFAULT_LAYOUT.height;
    (slider_x - 12.0..=slider_x + slider_width + 12.0).contains(&x)
        && (slider_y - 15.0 * scale_y..=slider_y + 15.0 * scale_y).contains(&y)
}

unsafe fn draw_preview(cr: *mut c_void, preview_pixbuf: Option<usize>) {
    let preview_geometry = preview_pixbuf.and_then(|pixbuf| {
        let pixbuf = pixbuf as *mut c_void;
        let width = gdk_pixbuf_get_width(pixbuf) as f64;
        let height = gdk_pixbuf_get_height(pixbuf) as f64;
        preview_cover_geometry(width, height).map(|geometry| (pixbuf, geometry))
    });
    if let Some((pixbuf, (scale, x, y))) = preview_geometry {
        cairo_save(cr);
        cairo_rectangle(cr, PREVIEW_X, PREVIEW_Y, PREVIEW_WIDTH, PREVIEW_HEIGHT);
        cairo_clip(cr);
        cairo_translate(cr, x, y);
        cairo_scale(cr, scale, scale);
        gdk_cairo_set_source_pixbuf(cr, pixbuf, 0.0, 0.0);
        cairo_paint(cr);
        cairo_restore(cr);
    } else {
        draw_text(
            cr,
            "NO PREVIEW",
            PREVIEW_X + 40.0,
            PREVIEW_Y + PREVIEW_HEIGHT * 0.55,
            11.0,
            (0.66, 0.84, 0.9, 0.8),
            true,
        );
    }
    cairo_rectangle(cr, PREVIEW_X, PREVIEW_Y, PREVIEW_WIDTH, PREVIEW_HEIGHT);
    cairo_set_source_rgba(cr, 0.42, 0.9, 1.0, 0.62);
    cairo_set_line_width(cr, 1.4);
    cairo_stroke(cr);
}

unsafe fn draw_button(
    cr: *mut c_void,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    label: &str,
    highlighted: bool,
) {
    if highlighted {
        cairo_rectangle(cr, x, y, width, height);
        cairo_set_source_rgba(cr, 0.2, 0.82, 1.0, 0.18);
        cairo_fill(cr);
    }
    cairo_rectangle(cr, x, y, width, height);
    cairo_set_source_rgba(cr, 0.48, 0.88, 1.0, if highlighted { 0.92 } else { 0.52 });
    cairo_set_line_width(cr, 1.1);
    cairo_stroke(cr);
    draw_centered_text(
        cr,
        label,
        x + width * 0.5,
        y + height * 0.64,
        10.0,
        (0.78, 0.95, 1.0, 0.98),
        true,
    );
}

unsafe fn draw_contrast_slider(
    cr: *mut c_void,
    contrast: f64,
    dragging: bool,
    width: f64,
    height: f64,
) {
    let progress = (contrast / MAX_CONTRAST).clamp(0.0, 1.0);
    let (slider_x, slider_y, slider_width) = contrast_slider_bounds(width, height);
    cairo_rectangle(cr, slider_x, slider_y - 2.0, slider_width, 4.0);
    cairo_set_source_rgba(cr, 0.18, 0.26, 0.55, 0.85);
    cairo_fill(cr);
    cairo_rectangle(cr, slider_x, slider_y - 2.0, slider_width * progress, 4.0);
    cairo_set_source_rgba(cr, 0.34, 0.55, 1.0, 0.98);
    cairo_fill(cr);
    cairo_arc(
        cr,
        slider_x + slider_width * progress,
        slider_y,
        if dragging { 8.0 } else { 6.0 },
        0.0,
        std::f64::consts::TAU,
    );
    cairo_set_source_rgba(cr, 0.82, 0.88, 1.0, 1.0);
    cairo_fill(cr);
}

unsafe fn draw_control_highlight(cr: *mut c_void, bounds: (f64, f64, f64, f64, &'static str)) {
    let (x, y, width, height, _) = bounds;
    cairo_rectangle(cr, x, y, width, height);
    cairo_set_source_rgba(cr, 0.26, 0.48, 1.0, 0.22);
    cairo_fill(cr);
}

unsafe fn draw_scaled_surface(
    cr: *mut c_void,
    surface: usize,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    source_width: f64,
    source_height: f64,
) {
    cairo_save(cr);
    cairo_translate(cr, x, y);
    cairo_scale(cr, width / source_width, height / source_height);
    cairo_set_source_surface(cr, surface as *mut c_void, 0.0, 0.0);
    cairo_paint(cr);
    cairo_restore(cr);
}

fn control_at(x: f64, y: f64, width: f64, height: f64) -> Option<Control> {
    [
        Control::Previous,
        Control::Next,
        Control::Shuffle,
        Control::Choose,
    ]
    .into_iter()
    .find(|control| {
        let (left, top, button_width, button_height, _) = control_bounds(*control, width, height);
        (left..=left + button_width).contains(&x) && (top..=top + button_height).contains(&y)
    })
}

fn logical_point(x: f64, y: f64, screen_w: i32, screen_h: i32) -> Point {
    let transform = viewport_transform(screen_w, screen_h);
    Point {
        x: (x - transform.offset_x) / transform.scale,
        y: (y - transform.offset_y) / transform.scale,
    }
}

fn relative_index(current: Option<usize>, delta: isize, len: usize) -> usize {
    match current {
        Some(index) => (index as isize + delta).rem_euclid(len as isize) as usize,
        None if delta < 0 => len - 1,
        None => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_layout_is_valid_and_sits_in_the_left_top_area() {
        assert!(validate_layout(DEFAULT_LAYOUT).is_ok());
        assert!(DEFAULT_LAYOUT.corners[0].x < 100.0);
        assert!(DEFAULT_LAYOUT.corners[0].y < 100.0);
        assert!(DEFAULT_LAYOUT.width >= 1000.0);
    }

    #[test]
    fn preview_cover_geometry_fills_and_centers_landscape_and_portrait_images() {
        for (source_width, source_height) in [(360.0, 152.0), (140.0, 224.0)] {
            let (scale, x, y) = preview_cover_geometry(source_width, source_height).unwrap();
            let scaled_width = source_width * scale;
            let scaled_height = source_height * scale;

            assert!(scaled_width >= PREVIEW_WIDTH);
            assert!(scaled_height >= PREVIEW_HEIGHT);
            assert!((x + scaled_width / 2.0 - (PREVIEW_X + PREVIEW_WIDTH / 2.0)).abs() < 1e-9);
            assert!((y + scaled_height / 2.0 - (PREVIEW_Y + PREVIEW_HEIGHT / 2.0)).abs() < 1e-9);
        }

        assert!(preview_cover_geometry(0.0, PREVIEW_HEIGHT).is_none());
    }

    #[test]
    fn preset_catalog_only_returns_supported_flowork_wallpapers() {
        let directory = test_directory("catalog");
        fs::write(directory.join("FLOWORK_BG_1.jpeg"), b"image").unwrap();
        fs::write(directory.join("flowork_bg_2.PNG"), b"image").unwrap();
        fs::write(directory.join("custom.png"), b"image").unwrap();
        fs::write(directory.join("FLOWORK_BG_3.txt"), b"not an image").unwrap();

        let wallpapers = read_wallpaper_presets(&directory).unwrap();
        assert_eq!(wallpapers.len(), 2);
        assert!(wallpapers[0].file_name().unwrap() < wallpapers[1].file_name().unwrap());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn current_wallpaper_config_preserves_equals_in_paths() {
        let directory = test_directory("config");
        let wallpaper = directory.join("my=wallpaper.jpeg");
        fs::write(&wallpaper, b"image").unwrap();
        let config = directory.join("wallpaper.conf");
        fs::write(&config, format!("current={}\n", wallpaper.display())).unwrap();

        assert_eq!(read_current_path(&config).unwrap(), Some(wallpaper));
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn saved_widget_position_is_loaded_for_the_locked_layout() {
        let directory = test_directory("saved-layout");
        let path = directory.join("wallpaper-widget.json");
        let mut saved_layout = DEFAULT_LAYOUT;
        saved_layout.corners[0].x += 120.0;
        saved_layout.corners[1].y += 24.0;
        fs::write(&path, serde_json::to_vec(&saved_layout).unwrap()).unwrap();

        assert_eq!(read_layout(&path).unwrap(), saved_layout);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn wallpaper_navigation_wraps_and_defaults_to_first_or_last() {
        assert_eq!(relative_index(Some(2), 1, 3), 0);
        assert_eq!(relative_index(Some(0), -1, 3), 2);
        assert_eq!(relative_index(None, 1, 3), 0);
        assert_eq!(relative_index(None, -1, 3), 2);
    }

    #[test]
    fn contrast_slider_persists_its_value_without_moving_the_widget() {
        let directory = test_directory("contrast");
        let settings_path = directory.join("wallpaper-widget-contrast.json");
        let mut widget = WallpaperWidget::with_state(
            DEFAULT_LAYOUT,
            Vec::new(),
            None,
            DEFAULT_CONTRAST,
            Some(settings_path.clone()),
        );
        let original_layout = widget.layout;
        let start = DEFAULT_LAYOUT.point_from_local(
            CONTRAST_SLIDER_X + CONTRAST_SLIDER_WIDTH * 0.3,
            CONTRAST_SLIDER_Y,
        );
        let end = DEFAULT_LAYOUT
            .point_from_local(CONTRAST_SLIDER_X + CONTRAST_SLIDER_WIDTH, CONTRAST_SLIDER_Y);

        assert_eq!(
            widget.pointer_press(1, start.x, start.y, 2560, 1080),
            Ok((true, false))
        );
        assert_eq!(
            widget.pointer_motion(end.x, end.y, 2560, 1080),
            (true, false)
        );
        assert_eq!(widget.pointer_release(), Ok(true));
        assert!((read_contrast(&settings_path).unwrap() - 1.0).abs() < 1e-12);
        assert_eq!(widget.layout, original_layout);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn legacy_max_contrast_maps_to_the_new_full_range() {
        let directory = test_directory("legacy-contrast");
        let settings_path = directory.join("wallpaper-widget-contrast.json");
        fs::write(&settings_path, b"0.6").unwrap();

        assert_eq!(read_contrast(&settings_path).unwrap(), MAX_CONTRAST);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn locked_widget_ignores_body_and_corner_drags() {
        let mut widget =
            WallpaperWidget::with_state(DEFAULT_LAYOUT, Vec::new(), None, DEFAULT_CONTRAST, None);
        let original = widget.layout;
        let body = Point {
            x: DEFAULT_LAYOUT.corners[0].x + 300.0,
            y: DEFAULT_LAYOUT.corners[0].y + 80.0,
        };
        assert_eq!(
            widget.pointer_press(1, body.x, body.y, 2560, 1080),
            Ok((false, false))
        );
        assert_eq!(
            widget.pointer_motion(body.x + 20.0, body.y + 12.0, 2560, 1080),
            (false, false)
        );
        assert_eq!(widget.pointer_release(), Ok(false));
        let corner = original.corners[0];
        assert_eq!(
            widget.pointer_press(1, corner.x, corner.y, 2560, 1080),
            Ok((false, false))
        );
        assert_eq!(
            widget.pointer_motion(corner.x + 10.0, corner.y + 5.0, 2560, 1080),
            (false, false)
        );
        assert_eq!(widget.pointer_release(), Ok(false));
        assert_eq!(widget.layout, original);
    }

    #[test]
    fn uploaded_wallpaper_is_copied_to_pictures_without_overwriting_files() {
        let directory = test_directory("upload");
        let source = directory.join("source");
        let pictures = directory.join("Pictures");
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("sunset.png"), b"new wallpaper").unwrap();
        fs::create_dir_all(&pictures).unwrap();
        fs::write(pictures.join("sunset.png"), b"existing picture").unwrap();

        let saved = copy_custom_wallpaper_to(&source.join("sunset.png"), &pictures).unwrap();
        assert_eq!(saved.file_name().unwrap(), "sunset (1).png");
        assert_eq!(fs::read(&saved).unwrap(), b"new wallpaper");
        assert_eq!(
            fs::read(pictures.join("sunset.png")).unwrap(),
            b"existing picture"
        );
        fs::remove_dir_all(directory).unwrap();
    }

    fn test_directory(name: &str) -> PathBuf {
        let path = env::temp_dir().join(format!(
            "flowork-wallpaper-widget-{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }
}
