use crate::desktop_scene::viewport_transform;
use crate::ffi::{
    cairo_image_surface_get_data, cairo_image_surface_get_height, cairo_image_surface_get_stride,
    cairo_image_surface_get_width, cairo_paint, cairo_restore, cairo_save, cairo_set_operator,
    cairo_set_source_surface, cairo_surface_flush, CAIRO_OPERATOR_OVER, CAIRO_OPERATOR_SCREEN,
};
use serde::Deserialize;
use std::collections::HashSet;
use std::ffi::c_void;
use std::sync::OnceLock;

const HIT_ALPHA_THRESHOLD: u8 = 16;
const ASSET_MANIFEST: &str = "tengah-desktop/manifest.json";
const MUSIC_PATTERN_MANIFEST: &str = "tengah-desktop/music-pattern.json";
const ASSET_DIRECTORY: &str = "tengah-desktop";

#[derive(Deserialize)]
struct Manifest {
    layers: Vec<ManifestLayer>,
}

#[derive(Clone, Copy, Deserialize)]
struct Bounds {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

#[derive(Deserialize)]
struct ManifestGlow {
    file: String,
    bounds: Bounds,
}

#[derive(Deserialize)]
struct ManifestLayer {
    hover_id: usize,
    file: String,
    bounds: Bounds,
    z_index: i32,
    #[serde(default)]
    hoverable: bool,
    glow: Option<ManifestGlow>,
}

struct Layer {
    hover_id: usize,
    z_index: i32,
    bounds: Bounds,
    surface: usize,
    hoverable: bool,
    glow_surface: Option<usize>,
    glow_bounds: Bounds,
    alpha: Vec<u8>,
}

struct Assets {
    layers: Vec<Layer>,
    input_rectangles: Vec<(i32, i32, i32, i32)>,
}

static ASSETS: OnceLock<Result<Assets, String>> = OnceLock::new();

fn cached_assets() -> Result<&'static Assets, String> {
    ASSETS
        .get_or_init(|| {
            let result = load_assets();
            if let Err(error) = &result {
                eprintln!("Could not load Tengah desktop layers: {error}");
            }
            result
        })
        .as_ref()
        .map_err(Clone::clone)
}

fn load_assets() -> Result<Assets, String> {
    let mut manifest: Manifest = crate::desktop_scene::load_flowork_asset_manifest(ASSET_MANIFEST)?;
    if manifest.layers.is_empty() {
        return Err("layer manifest contains no layers".to_owned());
    }
    let music_pattern: Manifest =
        crate::desktop_scene::load_flowork_asset_manifest(MUSIC_PATTERN_MANIFEST)?;
    manifest.layers.extend(music_pattern.layers);

    let mut ids = HashSet::new();
    let mut layers = Vec::with_capacity(manifest.layers.len());
    for entry in manifest.layers {
        if entry.bounds.width <= 0 || entry.bounds.height <= 0 {
            return Err(format!("invalid layer bounds for {}", entry.file));
        }
        let surface = crate::desktop_scene::load_flowork_skin_surface(&format!(
            "{ASSET_DIRECTORY}/{}",
            entry.file
        ))?;
        let (alpha, glow_surface, glow_bounds) = if entry.hoverable {
            if !ids.insert(entry.hover_id) {
                return Err(format!("duplicate hover id {}", entry.hover_id));
            }
            let glow = entry
                .glow
                .ok_or_else(|| format!("layer {} has no hover glow", entry.hover_id))?;
            if glow.bounds.width <= 0 || glow.bounds.height <= 0 {
                return Err(format!("invalid glow bounds for layer {}", entry.hover_id));
            }
            let glow_surface = crate::desktop_scene::load_flowork_skin_surface(&format!(
                "{ASSET_DIRECTORY}/{}",
                glow.file
            ))?;
            let glow_surface_ptr = glow_surface as *mut c_void;
            if unsafe { cairo_image_surface_get_width(glow_surface_ptr) } != glow.bounds.width
                || unsafe { cairo_image_surface_get_height(glow_surface_ptr) } != glow.bounds.height
            {
                return Err(format!(
                    "layer {} glow dimensions do not match its manifest bounds",
                    entry.hover_id
                ));
            }
            (
                unsafe { read_alpha(surface, entry.bounds, entry.hover_id)? },
                Some(glow_surface),
                glow.bounds,
            )
        } else {
            if entry.glow.is_some() {
                return Err(format!("static layer {} has a hover glow", entry.file));
            }
            (Vec::new(), None, entry.bounds)
        };
        layers.push(Layer {
            hover_id: entry.hover_id,
            z_index: entry.z_index,
            bounds: entry.bounds,
            surface,
            hoverable: entry.hoverable,
            glow_surface,
            glow_bounds,
            alpha,
        });
    }
    layers.sort_by_key(|layer| layer.z_index);

    let input_rectangles = layers.iter().flat_map(layer_input_rectangles).collect();
    Ok(Assets {
        layers,
        input_rectangles,
    })
}

unsafe fn read_alpha(surface: usize, bounds: Bounds, hover_id: usize) -> Result<Vec<u8>, String> {
    let surface = surface as *mut c_void;
    let width = cairo_image_surface_get_width(surface);
    let height = cairo_image_surface_get_height(surface);
    let stride = cairo_image_surface_get_stride(surface);
    if width != bounds.width || height != bounds.height || stride < width.saturating_mul(4) {
        return Err(format!(
            "layer {hover_id} surface dimensions do not match its manifest bounds"
        ));
    }
    cairo_surface_flush(surface);
    let data = cairo_image_surface_get_data(surface);
    if data.is_null() {
        return Err(format!("layer {hover_id} has no readable pixel data"));
    }
    let bytes = std::slice::from_raw_parts(data, stride as usize * height as usize);
    let mut alpha = Vec::with_capacity(width as usize * height as usize);
    for y in 0..height as usize {
        for x in 0..width as usize {
            let offset = y * stride as usize + x * 4;
            let pixel = u32::from_ne_bytes([
                bytes[offset],
                bytes[offset + 1],
                bytes[offset + 2],
                bytes[offset + 3],
            ]);
            alpha.push((pixel >> 24) as u8);
        }
    }
    Ok(alpha)
}

fn layer_input_rectangles(layer: &Layer) -> Vec<(i32, i32, i32, i32)> {
    if !layer.hoverable {
        return Vec::new();
    }
    let width = layer.bounds.width as usize;
    let height = layer.bounds.height as usize;
    let mut active = std::collections::HashMap::<(usize, usize), usize>::new();
    let mut rectangles = Vec::new();
    for y in 0..height {
        let row = &layer.alpha[y * width..(y + 1) * width];
        let mut spans = Vec::new();
        let mut x = 0;
        while x < width {
            if row[x] < HIT_ALPHA_THRESHOLD {
                x += 1;
                continue;
            }
            let start = x;
            while x < width && row[x] >= HIT_ALPHA_THRESHOLD {
                x += 1;
            }
            spans.push((start, x));
        }

        let previous = std::mem::take(&mut active);
        for (span, start_y) in previous {
            if spans.contains(&span) {
                active.insert(span, start_y);
            } else {
                rectangles.push((
                    layer.bounds.x + span.0 as i32,
                    layer.bounds.y + start_y as i32,
                    (span.1 - span.0) as i32,
                    (y - start_y) as i32,
                ));
            }
        }
        for span in spans {
            active.entry(span).or_insert(y);
        }
    }
    for (span, start_y) in active {
        rectangles.push((
            layer.bounds.x + span.0 as i32,
            layer.bounds.y + start_y as i32,
            (span.1 - span.0) as i32,
            (height - start_y) as i32,
        ));
    }
    rectangles
}

pub(crate) fn input_rectangles() -> Vec<(i32, i32, i32, i32)> {
    match cached_assets() {
        Ok(assets) => assets.input_rectangles.clone(),
        Err(_) => Vec::new(),
    }
}

pub(crate) fn hover_layer_bounds(
    hover_ids: std::ops::Range<usize>,
) -> Result<Vec<(i32, i32, i32, i32)>, String> {
    let assets = cached_assets()?;
    hover_ids
        .map(|hover_id| {
            let layer = assets
                .layers
                .iter()
                .find(|layer| layer.hoverable && layer.hover_id == hover_id)
                .ok_or_else(|| format!("hover layer {hover_id} is unavailable"))?;
            Ok((
                layer.bounds.x,
                layer.bounds.y,
                layer.bounds.width,
                layer.bounds.height,
            ))
        })
        .collect()
}

pub(crate) fn hover_target(x: f64, y: f64, screen_w: i32, screen_h: i32) -> Option<usize> {
    let assets = cached_assets().ok()?;
    hover_target_in_layers(&assets.layers, x, y, screen_w, screen_h)
}

fn hover_target_in_layers(
    layers: &[Layer],
    x: f64,
    y: f64,
    screen_w: i32,
    screen_h: i32,
) -> Option<usize> {
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    let viewport = viewport_transform(screen_w, screen_h);
    let logical_x = (x - viewport.offset_x) / viewport.scale;
    let logical_y = (y - viewport.offset_y) / viewport.scale;
    layers
        .iter()
        .rev()
        .filter(|layer| layer.hoverable)
        .find_map(|layer| {
            let local_x = (logical_x - layer.bounds.x as f64).floor();
            let local_y = (logical_y - layer.bounds.y as f64).floor();
            if local_x < 0.0
                || local_y < 0.0
                || local_x >= layer.bounds.width as f64
                || local_y >= layer.bounds.height as f64
            {
                return None;
            }
            let index = local_y as usize * layer.bounds.width as usize + local_x as usize;
            (layer.alpha[index] >= HIT_ALPHA_THRESHOLD).then_some(layer.hover_id)
        })
}

pub(crate) unsafe fn draw_layers(cr: *mut c_void, hovered_layer: Option<usize>) {
    let Ok(assets) = cached_assets() else {
        return;
    };
    cairo_save(cr);
    cairo_set_operator(cr, CAIRO_OPERATOR_OVER);
    for layer in &assets.layers {
        cairo_set_source_surface(
            cr,
            layer.surface as *mut c_void,
            layer.bounds.x as f64,
            layer.bounds.y as f64,
        );
        cairo_paint(cr);
    }
    if let Some(layer) = hovered_layer.and_then(|id| {
        assets
            .layers
            .iter()
            .find(|layer| layer.hoverable && layer.hover_id == id)
    }) {
        if let Some(glow_surface) = layer.glow_surface {
            cairo_set_operator(cr, CAIRO_OPERATOR_SCREEN);
            cairo_set_source_surface(
                cr,
                glow_surface as *mut c_void,
                layer.glow_bounds.x as f64,
                layer.glow_bounds.y as f64,
            );
            cairo_paint(cr);
        }
        if let Some(label) = dock_label(layer.hover_id) {
            let center_x = layer.bounds.x as f64 + layer.bounds.width as f64 * 0.5;
            let label_y = layer.bounds.y as f64 - 17.0;
            crate::desktop_scene::draw_centered_text(
                cr,
                label,
                center_x + 1.0,
                label_y + 1.0,
                15.0,
                (0.04, 0.12, 0.18, 0.95),
                true,
            );
            crate::desktop_scene::draw_centered_text(
                cr,
                label,
                center_x,
                label_y,
                15.0,
                (0.84, 0.97, 1.0, 1.0),
                true,
            );
        }
    }
    cairo_restore(cr);
}

fn dock_label(hover_id: usize) -> Option<&'static str> {
    match hover_id {
        9 => Some("Screenshot"),
        10 => Some("Pisah Vokal & Musik"),
        11 => Some("Percepat ke 59 Detik"),
        12 => Some("Mastering Vokal + Bas"),
        13 => Some("Pisah Playlist Musik/Video"),
        14 => Some("Video Musik 4K"),
        15 => Some("Cover Generator"),
        16 => Some("F-Cleaner"),
        18 => Some("Menu Daya & Jaringan"),
        19 => Some("Shutdown Timer"),
        20 => Some("Shutdown"),
        21 => Some("Restart"),
        22 => Some("Volume"),
        23 => Some("Wi-Fi & Jaringan"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        dock_label, hover_target_in_layers, layer_input_rectangles, load_assets, Bounds, Layer,
    };

    fn test_layer(hover_id: usize, z_index: i32, bounds: Bounds, alpha: Vec<u8>) -> Layer {
        Layer {
            hover_id,
            z_index,
            bounds,
            surface: 0,
            hoverable: true,
            glow_surface: Some(0),
            glow_bounds: bounds,
            alpha,
        }
    }

    #[test]
    fn alpha_masks_hit_the_artwork_but_not_its_open_center() {
        let frame = test_layer(
            0,
            0,
            Bounds {
                x: 10,
                y: 10,
                width: 5,
                height: 5,
            },
            vec![
                255, 255, 255, 255, 255, 255, 0, 0, 0, 255, 255, 0, 0, 0, 255, 255, 0, 0, 0, 255,
                255, 255, 255, 255, 255,
            ],
        );
        let layers = [frame];
        assert_eq!(
            hover_target_in_layers(&layers, 10.0, 12.0, 2560, 1080),
            Some(0)
        );
        assert_eq!(
            hover_target_in_layers(&layers, 12.0, 12.0, 2560, 1080),
            None
        );
    }

    #[test]
    fn dock_layers_have_independent_hover_targets() {
        let layers = [
            test_layer(
                8,
                30,
                Bounds {
                    x: 20,
                    y: 20,
                    width: 10,
                    height: 4,
                },
                vec![255; 40],
            ),
            test_layer(
                9,
                31,
                Bounds {
                    x: 22,
                    y: 21,
                    width: 3,
                    height: 2,
                },
                vec![255; 6],
            ),
            test_layer(
                18,
                40,
                Bounds {
                    x: 40,
                    y: 20,
                    width: 5,
                    height: 4,
                },
                vec![255; 20],
            ),
        ];
        assert_eq!(
            hover_target_in_layers(&layers, 23.0, 21.0, 2560, 1080),
            Some(9)
        );
        assert_eq!(
            hover_target_in_layers(&layers, 41.0, 21.0, 2560, 1080),
            Some(18)
        );
    }

    #[test]
    fn frame_input_region_does_not_cover_the_transparent_center() {
        let frame = test_layer(
            0,
            0,
            Bounds {
                x: 10,
                y: 10,
                width: 5,
                height: 5,
            },
            vec![
                255, 255, 255, 255, 255, 255, 0, 0, 0, 255, 255, 0, 0, 0, 255, 255, 0, 0, 0, 255,
                255, 255, 255, 255, 255,
            ],
        );
        assert!(!layer_input_rectangles(&frame)
            .iter()
            .any(|(x, y, width, height)| {
                *x <= 12 && *y <= 12 && *x + *width > 12 && *y + *height > 12
            }));
    }

    #[test]
    fn static_layers_draw_without_becoming_hover_targets() {
        let frame = Layer {
            hover_id: 0,
            z_index: 0,
            bounds: Bounds {
                x: 10,
                y: 10,
                width: 5,
                height: 5,
            },
            surface: 0,
            hoverable: false,
            glow_surface: None,
            glow_bounds: Bounds {
                x: 10,
                y: 10,
                width: 5,
                height: 5,
            },
            alpha: Vec::new(),
        };

        assert!(layer_input_rectangles(&frame).is_empty());
        assert_eq!(
            hover_target_in_layers(&[frame], 12.0, 12.0, 2560, 1080),
            None
        );
    }

    #[test]
    fn music_pattern_assets_load_with_individual_hover_targets() {
        let assets = load_assets().expect("desktop artwork and music pattern assets");
        let music_buttons = assets
            .layers
            .iter()
            .filter(|layer| (54..=79).contains(&layer.hover_id))
            .collect::<Vec<_>>();
        assert_eq!(music_buttons.len(), 26);
        assert!(music_buttons.iter().all(|layer| layer.hoverable));
        assert_eq!(
            assets
                .layers
                .iter()
                .filter(|layer| {
                    !layer.hoverable
                        && matches!(layer.bounds.x, 1339 | 1754)
                        && matches!(layer.bounds.y, 395 | 727)
                })
                .count(),
            2
        );
    }

    #[test]
    fn dock_labels_are_only_defined_for_app_icons() {
        assert_eq!(dock_label(9), Some("Screenshot"));
        assert_eq!(dock_label(16), Some("F-Cleaner"));
        assert_eq!(dock_label(18), Some("Menu Daya & Jaringan"));
        assert_eq!(dock_label(19), Some("Shutdown Timer"));
        assert_eq!(dock_label(20), Some("Shutdown"));
        assert_eq!(dock_label(21), Some("Restart"));
        assert_eq!(dock_label(22), Some("Volume"));
        assert_eq!(dock_label(23), Some("Wi-Fi & Jaringan"));
        assert_eq!(dock_label(8), None);
        assert_eq!(dock_label(17), None);
    }
}
