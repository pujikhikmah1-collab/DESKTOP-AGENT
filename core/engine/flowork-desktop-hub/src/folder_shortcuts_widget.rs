use crate::desktop_scene::{draw_centered_text, viewport_transform};
use crate::ffi::*;
use crate::widget_geometry::{point_in_polygon, polygon_path, Point, QuadLayout};
use serde::Deserialize;
use std::env;
use std::ffi::c_void;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

const PANEL_X: f64 = 2010.0;
const PANEL_Y: f64 = 369.0;
const PANEL_WIDTH: f64 = 255.0;
const PANEL_HEIGHT: f64 = 360.0;
const DEFAULT_LABEL_POSITIONS: [Point; 6] = [
    Point { x: 64.0, y: 92.0 },
    Point { x: 190.0, y: 92.0 },
    Point { x: 64.0, y: 190.0 },
    Point { x: 190.0, y: 190.0 },
    Point { x: 64.0, y: 288.0 },
    Point { x: 190.0, y: 288.0 },
];

const DEFAULT_LAYOUT: QuadLayout = QuadLayout {
    width: PANEL_WIDTH,
    height: PANEL_HEIGHT,
    corners: [
        Point {
            x: PANEL_X,
            y: PANEL_Y,
        },
        Point {
            x: PANEL_X + PANEL_WIDTH,
            y: PANEL_Y,
        },
        Point {
            x: PANEL_X + PANEL_WIDTH,
            y: PANEL_Y + PANEL_HEIGHT,
        },
        Point {
            x: PANEL_X,
            y: PANEL_Y + PANEL_HEIGHT,
        },
    ],
};

#[derive(Clone)]
struct FolderShortcut {
    label: &'static str,
    path: PathBuf,
    accent: (f64, f64, f64, f64),
}

fn validate_labels(labels: [Point; 6], layout: QuadLayout) -> Result<(), String> {
    if labels.iter().any(|label| {
        !label.x.is_finite()
            || !label.y.is_finite()
            || !(0.0..=layout.width).contains(&label.x)
            || !(0.0..=layout.height).contains(&label.y)
    }) {
        return Err("folder shortcut label positions are outside the widget".to_owned());
    }
    Ok(())
}

fn default_label_positions() -> [Point; 6] {
    DEFAULT_LABEL_POSITIONS
}

#[derive(Deserialize)]
struct SavedLayout {
    width: f64,
    height: f64,
    corners: [Point; 4],
    #[serde(default = "default_label_positions")]
    labels: [Point; 6],
}

pub(crate) struct FolderShortcutsWidget {
    shortcuts: [FolderShortcut; 6],
    layout: QuadLayout,
    labels: [Point; 6],
    hovered: Option<usize>,
}

impl FolderShortcutsWidget {
    pub(crate) fn new() -> Result<Self, String> {
        let config_path = config_path()?;
        let (layout, labels) = match fs::read(&config_path) {
            Ok(contents) => {
                let saved: SavedLayout = serde_json::from_slice(&contents).map_err(|error| {
                    format!(
                        "could not parse folder shortcuts settings {}: {error}",
                        config_path.display()
                    )
                })?;
                (
                    QuadLayout {
                        width: saved.width,
                        height: saved.height,
                        corners: saved.corners,
                    },
                    saved.labels,
                )
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                (DEFAULT_LAYOUT, DEFAULT_LABEL_POSITIONS)
            }
            Err(error) => {
                return Err(format!(
                    "could not read folder shortcuts settings {}: {error}",
                    config_path.display()
                ))
            }
        };
        validate_layout(layout)?;
        validate_labels(labels, layout)?;
        Ok(Self::with_layout(layout, labels))
    }

    pub(crate) fn fallback() -> Self {
        Self::with_layout(DEFAULT_LAYOUT, DEFAULT_LABEL_POSITIONS)
    }

    fn with_layout(layout: QuadLayout, labels: [Point; 6]) -> Self {
        let home = env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/home/mrflow"));
        let repo = home.join("flowork-os-repo");
        Self {
            shortcuts: [
                FolderShortcut {
                    label: "Downloads",
                    path: home.join("Downloads"),
                    accent: (0.28, 0.92, 1.0, 1.0),
                },
                FolderShortcut {
                    label: "Documents",
                    path: home.join("Documents"),
                    accent: (1.0, 0.58, 0.82, 1.0),
                },
                FolderShortcut {
                    label: "Pictures",
                    path: home.join("Pictures"),
                    accent: (1.0, 0.82, 0.38, 1.0),
                },
                FolderShortcut {
                    label: "Music",
                    path: home.join("Music"),
                    accent: (0.62, 0.88, 0.58, 1.0),
                },
                FolderShortcut {
                    label: "Videos",
                    path: home.join("Videos"),
                    accent: (0.74, 0.68, 1.0, 1.0),
                },
                FolderShortcut {
                    label: "Repository",
                    path: repo,
                    accent: (0.98, 0.72, 0.48, 1.0),
                },
            ],
            layout,
            labels,
            hovered: None,
        }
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
        for (index, shortcut) in self.shortcuts.iter().enumerate() {
            let column = (index % 2) as f64;
            let row = (index / 2) as f64;
            let center_x = 64.0 + column * 126.0;
            let center_y = 58.0 + row * 98.0;
            if self.hovered == Some(index) {
                draw_folder_glow(cr, center_x, center_y - 28.0, shortcut.accent);
            }
            draw_folder_icon(cr, center_x, center_y - 28.0, shortcut.accent);
            let label = self.labels[index];
            draw_centered_text(
                cr,
                shortcut.label,
                label.x + 1.1,
                label.y + 1.1,
                16.0,
                (0.0, 0.0, 0.0, 0.92),
                true,
            );
            draw_centered_text(
                cr,
                shortcut.label,
                label.x,
                label.y,
                16.0,
                (0.94, 0.98, 1.0, 0.98),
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
    ) -> Result<bool, String> {
        if button != 1 {
            return Ok(false);
        }
        let point = self.logical_point(x, y, screen_w, screen_h);
        let Some((local_x, local_y)) = self.layout.local_point(point) else {
            return Ok(false);
        };
        let index = self.shortcuts.iter().enumerate().find_map(|(index, _)| {
            let column = (index % 2) as f64;
            let row = (index / 2) as f64;
            let left = 8.0 + column * 126.0;
            let top = 8.0 + row * 98.0;
            (local_x >= left && local_x <= left + 112.0 && local_y >= top && local_y <= top + 86.0)
                .then_some(index)
        });
        if let Some(index) = index {
            open_folder(&self.shortcuts[index].path)?;
            return Ok(true);
        }
        Ok(false)
    }

    pub(crate) fn pointer_motion(&mut self, x: f64, y: f64, screen_w: i32, screen_h: i32) -> bool {
        let point = self.logical_point(x, y, screen_w, screen_h);
        let next_hover = if point_in_polygon(self.layout.corners, point) {
            self.layout
                .local_point(point)
                .and_then(|(local_x, local_y)| shortcut_at(local_x, local_y))
        } else {
            None
        };
        let changed = self.hovered != next_hover;
        self.hovered = next_hover;
        changed
    }

    pub(crate) fn pointer_leave(&mut self) -> bool {
        self.hovered.take().is_some()
    }

    fn logical_point(&self, x: f64, y: f64, screen_w: i32, screen_h: i32) -> Point {
        let (x, y) = logical_point(x, y, screen_w, screen_h);
        Point { x, y }
    }
}

fn validate_layout(layout: QuadLayout) -> Result<(), String> {
    layout.validate()?;
    if layout.width < 200.0
        || layout.width > 700.0
        || layout.height < 220.0
        || layout.height > 700.0
    {
        return Err("folder shortcuts layout is outside the supported size".to_owned());
    }
    Ok(())
}

fn config_path() -> Result<PathBuf, String> {
    let config_home = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .ok_or_else(|| "could not determine folder shortcuts settings directory".to_owned())?;
    Ok(config_home.join("flowork").join("folder-shortcuts.json"))
}

fn logical_point(x: f64, y: f64, screen_w: i32, screen_h: i32) -> (f64, f64) {
    let transform = viewport_transform(screen_w, screen_h);
    (
        (x - transform.offset_x) / transform.scale,
        (y - transform.offset_y) / transform.scale,
    )
}

fn shortcut_at(local_x: f64, local_y: f64) -> Option<usize> {
    (0..6).find(|index| {
        let column = (*index % 2) as f64;
        let row = (*index / 2) as f64;
        let left = 8.0 + column * 126.0;
        let top = 8.0 + row * 98.0;
        local_x >= left && local_x <= left + 112.0 && local_y >= top && local_y <= top + 86.0
    })
}

fn open_folder(path: &Path) -> Result<(), String> {
    if !path.is_dir() {
        return Err(format!("Folder tidak tersedia: {}", path.display()));
    }
    Command::new("xdg-open")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Tidak dapat membuka {}: {error}", path.display()))
}

unsafe fn draw_folder_glow(
    cr: *mut c_void,
    center_x: f64,
    top_y: f64,
    accent: (f64, f64, f64, f64),
) {
    for (width, alpha) in [(12.0, 0.07), (7.0, 0.14), (3.0, 0.28)] {
        cairo_set_source_rgba(cr, accent.0, accent.1, accent.2, alpha);
        cairo_set_line_width(cr, width);
        cairo_rectangle(cr, center_x - 31.0, top_y - 1.0, 62.0, 49.0);
        cairo_stroke(cr);
    }
}

unsafe fn draw_folder_icon(
    cr: *mut c_void,
    center_x: f64,
    top_y: f64,
    accent: (f64, f64, f64, f64),
) {
    cairo_set_source_rgba(cr, accent.0, accent.1, accent.2, 0.38);
    cairo_rectangle(cr, center_x - 28.0, top_y + 8.0, 56.0, 36.0);
    cairo_fill(cr);
    cairo_set_source_rgba(cr, accent.0, accent.1, accent.2, 0.92);
    cairo_set_line_width(cr, 2.0);
    cairo_rectangle(cr, center_x - 28.0, top_y + 8.0, 56.0, 36.0);
    cairo_stroke(cr);
    cairo_rectangle(cr, center_x - 22.0, top_y + 2.0, 24.0, 11.0);
    cairo_stroke(cr);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_widget_has_expected_panel_and_six_folders() {
        let widget = FolderShortcutsWidget::with_layout(DEFAULT_LAYOUT, DEFAULT_LABEL_POSITIONS);
        assert_eq!(widget.shortcuts.len(), 6);
        assert_eq!(widget.input_rectangle(), (2010, 369, 255, 360));
    }

    #[test]
    fn hovering_shortcut_triggers_redraw_without_moving_layout() {
        let mut widget =
            FolderShortcutsWidget::with_layout(DEFAULT_LAYOUT, DEFAULT_LABEL_POSITIONS);
        assert!(widget.pointer_motion(2060.0, 420.0, 2560, 1080));
        assert_eq!(widget.hovered, Some(0));
        assert!(widget.pointer_leave());
        assert_eq!(widget.hovered, None);
    }

    #[test]
    fn right_click_does_not_enable_a_position_editor() {
        let mut widget =
            FolderShortcutsWidget::with_layout(DEFAULT_LAYOUT, DEFAULT_LABEL_POSITIONS);
        let before_layout = widget.layout;
        let before_labels = widget.labels;
        assert!(!widget.pointer_press(3, 2200.0, 680.0, 2560, 1080).unwrap());
        assert_eq!(widget.layout, before_layout);
        assert_eq!(widget.labels, before_labels);
    }

    #[test]
    fn old_saved_layout_keeps_default_caption_positions() {
        let saved: SavedLayout = serde_json::from_str(
            r#"{"width":255.0,"height":360.0,"corners":[{"x":2010.0,"y":369.0},{"x":2265.0,"y":369.0},{"x":2265.0,"y":729.0},{"x":2010.0,"y":729.0}]}"#,
        )
        .unwrap();
        assert_eq!(saved.labels, DEFAULT_LABEL_POSITIONS);
    }
}
