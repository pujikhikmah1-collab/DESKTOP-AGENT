use crate::ffi::*;
use std::ffi::{c_void, CStr, CString};
use std::path::{Path, PathBuf};

const REFERENCE_WIDTH: f64 = 2560.0;
const REFERENCE_HEIGHT: f64 = 1080.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportTransform {
    pub scale: f64,
    pub offset_x: f64,
    pub offset_y: f64,
}

impl ViewportTransform {
    pub unsafe fn apply(self, cr: *mut c_void) {
        cairo_translate(cr, self.offset_x, self.offset_y);
        cairo_scale(cr, self.scale, self.scale);
    }
}

pub fn viewport_transform(screen_w: i32, screen_h: i32) -> ViewportTransform {
    let width = screen_w.max(1) as f64;
    let height = screen_h.max(1) as f64;
    let scale = (width / REFERENCE_WIDTH).min(height / REFERENCE_HEIGHT);
    ViewportTransform {
        scale,
        offset_x: (width - REFERENCE_WIDTH * scale) * 0.5,
        offset_y: (height - REFERENCE_HEIGHT * scale) * 0.5,
    }
}

pub(crate) fn load_flowork_asset_manifest<T: serde::de::DeserializeOwned>(
    filename: &str,
) -> Result<T, String> {
    let path = flowork_asset_path(filename)?;
    let contents = std::fs::read_to_string(&path)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    serde_json::from_str(&contents)
        .map_err(|error| format!("could not parse {}: {error}", path.display()))
}

pub(crate) fn load_flowork_skin_surface(filename: &str) -> Result<usize, String> {
    let path = flowork_asset_path(filename)?;
    load_png_surface(&path)
}

pub(crate) fn load_png_surface(path: &Path) -> Result<usize, String> {
    let path_string = path.to_string_lossy();
    let path_cstring = CString::new(path_string.as_bytes())
        .map_err(|error| format!("invalid asset path: {error}"))?;
    let surface = unsafe { cairo_image_surface_create_from_png(path_cstring.as_ptr()) };
    if surface.is_null() {
        return Err(format!(
            "Cairo returned a null surface for {}",
            path.display()
        ));
    }
    let status = unsafe { cairo_surface_status(surface) };
    if status != 0 {
        let status_message = unsafe {
            let message = cairo_status_to_string(status);
            if message.is_null() {
                "unknown Cairo status".to_owned()
            } else {
                CStr::from_ptr(message).to_string_lossy().into_owned()
            }
        };
        unsafe { cairo_surface_destroy(surface) };
        return Err(format!("{}: {status_message}", path.display()));
    }
    Ok(surface as usize)
}

fn flowork_asset_path(filename: &str) -> Result<PathBuf, String> {
    let asset_paths = [
        Path::new("/opt/floworkos/engine/flowork-desktop-hub/assets").join(filename),
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(filename),
    ];
    asset_paths
        .into_iter()
        .find(|path| path.is_file())
        .ok_or_else(|| format!("asset file was not found: {filename}"))
}

pub(crate) unsafe fn draw_scene_layers(
    cr: *mut c_void,
    screen_w: i32,
    screen_h: i32,
    hovered_tengah_layer: Option<usize>,
) {
    cairo_save(cr);
    viewport_transform(screen_w, screen_h).apply(cr);
    crate::tengah_scene::draw_layers(cr, hovered_tengah_layer);
    cairo_restore(cr);
}

pub(crate) unsafe fn draw_readable_text(
    cr: *mut c_void,
    value: &str,
    x: f64,
    y: f64,
    size: f64,
    color: (f64, f64, f64, f64),
    bold: bool,
) {
    draw_text(
        cr,
        value,
        x + 1.2,
        y + 1.2,
        size,
        (0.0, 0.0, 0.0, 0.96),
        bold,
    );
    draw_text(cr, value, x, y, size, color, bold);
}

pub(crate) unsafe fn draw_text(
    cr: *mut c_void,
    value: &str,
    x: f64,
    y: f64,
    size: f64,
    color: (f64, f64, f64, f64),
    bold: bool,
) {
    let font = CString::new("Sans").expect("font name is valid");
    let text = CString::new(value.replace('\0', " ")).expect("text contains no nul");
    cairo_select_font_face(
        cr,
        font.as_ptr(),
        CAIRO_FONT_SLANT_NORMAL,
        if bold {
            CAIRO_FONT_WEIGHT_BOLD
        } else {
            CAIRO_FONT_WEIGHT_NORMAL
        },
    );
    cairo_set_font_size(cr, size.max(1.0));
    cairo_set_source_rgba(cr, color.0, color.1, color.2, color.3);
    cairo_move_to(cr, x, y);
    cairo_show_text(cr, text.as_ptr());
    cairo_new_path(cr);
}

pub(crate) unsafe fn draw_centered_text(
    cr: *mut c_void,
    value: &str,
    center_x: f64,
    y: f64,
    size: f64,
    color: (f64, f64, f64, f64),
    bold: bool,
) {
    let font = CString::new("Sans").expect("font name is valid");
    let text = CString::new(value.replace('\0', " ")).expect("text contains no nul");
    cairo_select_font_face(
        cr,
        font.as_ptr(),
        CAIRO_FONT_SLANT_NORMAL,
        if bold {
            CAIRO_FONT_WEIGHT_BOLD
        } else {
            CAIRO_FONT_WEIGHT_NORMAL
        },
    );
    cairo_set_font_size(cr, size.max(1.0));
    let mut extents = cairo_text_extents_t {
        x_bearing: 0.0,
        y_bearing: 0.0,
        width: 0.0,
        height: 0.0,
        x_advance: 0.0,
        y_advance: 0.0,
    };
    cairo_text_extents(cr, text.as_ptr(), &mut extents);
    draw_text(
        cr,
        value,
        center_x - (extents.x_bearing + extents.width * 0.5),
        y,
        size,
        color,
        bold,
    );
}
