#[path = "../ffi.rs"]
mod ffi;
#[path = "../shared_settings.rs"]
mod shared_settings;

use ffi::*;
use std::env;
use std::ffi::{c_char, c_int, c_uint, c_void, CStr, CString, OsString};
use std::fs;
use std::io;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr;

const WINDOW_WIDTH: i32 = 1066;
const WINDOW_HEIGHT: i32 = 662;
const BACKGROUND_X: i32 = 737;
const BACKGROUND_Y: i32 = 210;
const BACKGROUND_PATH: &str = "/opt/floworkos/assets/flowork-glass-background.png";
const LIST_X: f64 = 52.0;
const LIST_Y: f64 = 138.0;
const LIST_WIDTH: f64 = 962.0;
const LIST_HEIGHT: f64 = 450.0;
const LIST_CONTENT_X: f64 = 66.0;
const LIST_CONTENT_Y: f64 = 148.0;
const LIST_CONTENT_WIDTH: f64 = 934.0;
const LIST_CONTENT_HEIGHT: f64 = 420.0;
const ROW_HEIGHT: f64 = 38.0;
const VISIBLE_ROWS: usize = 11;
const MIN_WINDOW_OPACITY: f64 = 0.25;
const GDK_KEY_PRESS_MASK: c_int = 1 << 10;
const GDK_BUTTON_PRESS: c_int = 4;
const GDK_2BUTTON_PRESS: c_int = 5;
const GDK_MOD1_MASK: u32 = 1 << 3;
const GDK_KEY_ESCAPE: u32 = 0xff1b;
const GDK_KEY_RETURN: u32 = 0xff0d;
const GDK_KEY_KP_ENTER: u32 = 0xff8d;
const GDK_KEY_UP: u32 = 0xff52;
const GDK_KEY_DOWN: u32 = 0xff54;

struct FileEntry {
    path: PathBuf,
    name: String,
    is_directory: bool,
}

struct FloworkFilesState {
    background: *mut c_void,
    window: *mut c_void,
    current_path: PathBuf,
    entries: Vec<FileEntry>,
    selected_index: Option<usize>,
    scroll_offset: usize,
    status: String,
    wallpaper_contrast_settings_path: PathBuf,
    opacity_settings_path: PathBuf,
    file_manager_opacity: f64,
    opacity_refresh_source: c_uint,
    last_opacity_error: Option<String>,
}

#[repr(C)]
struct GdkEventKey {
    event_type: c_int,
    window: *mut c_void,
    send_event: i8,
    time: u32,
    state: u32,
    keyval: u32,
}

fn main() {
    match run() {
        Ok(code) => std::process::exit(code),
        Err(error) => {
            eprintln!("Flowork Files: {error}");
            notify_error(&error);
            std::process::exit(2);
        }
    }
}

fn run() -> Result<i32, String> {
    let (location, check_health) = parse_arguments()?;
    let start_path = resolve_location(location.as_deref())?;
    let entries = list_directory(&start_path)
        .map_err(|error| format!("cannot read {}: {error}", start_path.display()))?;
    let background_path = PathBuf::from(BACKGROUND_PATH);
    let background_text = background_path.to_string_lossy();
    let background_c = CString::new(background_text.as_bytes())
        .map_err(|error| format!("invalid background path: {error}"))?;

    unsafe {
        let background = cairo_image_surface_create_from_png(background_c.as_ptr());
        if background.is_null() {
            return Err(format!(
                "could not load required artwork {}",
                background_path.display()
            ));
        }
        let surface_status = cairo_surface_status(background);
        if surface_status != 0 {
            let detail = cairo_status_to_string(surface_status);
            let message = if detail.is_null() {
                "unknown Cairo error".to_owned()
            } else {
                CStr::from_ptr(detail).to_string_lossy().into_owned()
            };
            cairo_surface_destroy(background);
            return Err(format!(
                "could not load {}: {message}",
                background_path.display()
            ));
        }
        if check_health {
            cairo_surface_destroy(background);
            println!("HEALTH_OK: Flowork Files can read the artwork and start folder.");
            return Ok(0);
        }
        let wallpaper_contrast_settings_path = shared_settings::wallpaper_contrast_settings_path()?;
        let opacity_settings_path = wallpaper_contrast_settings_path
            .with_file_name(shared_settings::FILE_MANAGER_OPACITY_FILE);
        let file_manager_opacity = shared_settings::read_file_manager_opacity(
            &opacity_settings_path,
            &wallpaper_contrast_settings_path,
        )?;

        gtk_init(ptr::null_mut(), ptr::null_mut());
        let display = gdk_display_get_default();
        if display.is_null() {
            cairo_surface_destroy(background);
            return Err("could not access the Wayland display".to_owned());
        }
        let display_name = gdk_display_get_name(display);
        if display_name.is_null()
            || !CStr::from_ptr(display_name)
                .to_bytes()
                .starts_with(b"wayland")
        {
            cairo_surface_destroy(background);
            return Err(
                "transparent Flowork Files requires Wayland with GTK layer-shell support"
                    .to_owned(),
            );
        }

        let screen = gdk_screen_get_default();
        if screen.is_null() {
            cairo_surface_destroy(background);
            return Err("could not access the GTK screen".to_owned());
        }
        let window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        if window.is_null() {
            cairo_surface_destroy(background);
            return Err("could not create the Flowork Files window".to_owned());
        }
        let layer_shell_library = match configure_layer_shell(window) {
            Ok(library) => library,
            Err(error) => {
                gtk_widget_destroy(window);
                cairo_surface_destroy(background);
                return Err(error);
            }
        };

        let title = CString::new("Flowork Files").expect("window title is valid");
        gtk_window_set_title(window, title.as_ptr());
        gtk_window_set_default_size(window, WINDOW_WIDTH, WINDOW_HEIGHT);
        gtk_window_set_resizable(window, 0);
        gtk_window_set_decorated(window, 0);
        gtk_window_set_accept_focus(window, 1);
        gtk_widget_set_app_paintable(window, 1);
        let visual = gdk_screen_get_rgba_visual(screen);
        if visual.is_null() {
            gtk_widget_destroy(window);
            cairo_surface_destroy(background);
            return Err("the display does not provide an RGBA visual".to_owned());
        }
        gtk_widget_set_visual(window, visual);
        gtk_widget_set_opacity(window, window_opacity_from_slider(file_manager_opacity));
        gtk_widget_add_events(
            window,
            GDK_BUTTON_PRESS_MASK | GDK_KEY_PRESS_MASK | GDK_SCROLL_MASK,
        );
        gtk_widget_realize(window);
        if let Err(error) = configure_input_region(window, entries.len()) {
            gtk_widget_destroy(window);
            cairo_surface_destroy(background);
            return Err(error);
        }

        let state = Box::new(FloworkFilesState {
            background,
            window,
            current_path: start_path,
            status: count_status(&entries),
            entries,
            selected_index: None,
            scroll_offset: 0,
            wallpaper_contrast_settings_path,
            opacity_settings_path,
            file_manager_opacity,
            opacity_refresh_source: 0,
            last_opacity_error: None,
        });
        let state_pointer = Box::into_raw(state) as *mut c_void;
        connect_signal(window, "draw", on_draw as *const (), state_pointer);
        connect_signal(
            window,
            "button-press-event",
            on_button_press as *const (),
            state_pointer,
        );
        connect_signal(
            window,
            "scroll-event",
            on_scroll as *const (),
            state_pointer,
        );
        connect_signal(
            window,
            "key-press-event",
            on_key_press as *const (),
            state_pointer,
        );
        connect_signal(window, "destroy", on_destroy as *const (), state_pointer);

        gtk_widget_show_all(window);
        let refresh_source = g_timeout_add(500, Some(on_opacity_refresh), state_pointer);
        if refresh_source == 0 {
            let message = "could not start Wallpaper widget opacity refresh";
            eprintln!("Flowork Files: {message}");
            notify_error(message);
        } else {
            (*(state_pointer as *mut FloworkFilesState)).opacity_refresh_source = refresh_source;
        }
        let _keep_layer_shell_loaded = layer_shell_library;
        gtk_main();
    }
    Ok(0)
}

fn parse_arguments() -> Result<(Option<String>, bool), String> {
    let mut location = None;
    let mut check_health = false;
    for argument in env::args_os().skip(1) {
        let argument = argument.to_string_lossy().into_owned();
        if argument == "--check-health" {
            check_health = true;
        } else if argument.starts_with('-') {
            return Err(format!("unknown option: {argument}"));
        } else if location.replace(argument).is_some() {
            return Err("only one folder or file can be opened at a time".to_owned());
        }
    }
    Ok((location, check_health))
}

fn resolve_location(value: Option<&str>) -> Result<PathBuf, String> {
    let Some(value) = value else {
        return home_directory();
    };

    let expanded = if value == "~" {
        home_directory()?
    } else if let Some(remainder) = value.strip_prefix("~/") {
        home_directory()?.join(remainder)
    } else if let Some(uri_path) = value.strip_prefix("file://") {
        if !uri_path.starts_with('/') {
            return Err("only local file:// URLs are supported".to_owned());
        }
        PathBuf::from(OsString::from_vec(percent_decode(uri_path)?))
    } else if value.contains("://") {
        return Err("Flowork Files supports local paths only".to_owned());
    } else {
        PathBuf::from(value)
    };

    if !expanded.exists() {
        return Err(format!("folder or file not found: {}", expanded.display()));
    }
    let resolved = fs::canonicalize(&expanded)
        .map_err(|error| format!("cannot access {}: {error}", expanded.display()))?;
    if resolved.is_file() {
        resolved
            .parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| format!("file has no parent folder: {}", resolved.display()))
    } else if resolved.is_dir() {
        Ok(resolved)
    } else {
        Err(format!("not a folder or file: {}", resolved.display()))
    }
}

fn home_directory() -> Result<PathBuf, String> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set".to_owned())
}

fn percent_decode(value: &str) -> Result<Vec<u8>, String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return Err("invalid percent escape in file URL".to_owned());
            }
            let high = hex_value(bytes[index + 1])
                .ok_or_else(|| "invalid percent escape in file URL".to_owned())?;
            let low = hex_value(bytes[index + 2])
                .ok_or_else(|| "invalid percent escape in file URL".to_owned())?;
            decoded.push((high << 4) | low);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    Ok(decoded)
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn list_directory(directory: &Path) -> io::Result<Vec<FileEntry>> {
    let mut entries = Vec::new();
    for result in fs::read_dir(directory)? {
        let entry = result?;
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let file_type = entry.file_type()?;
        let is_directory = if file_type.is_symlink() {
            match entry.metadata() {
                Ok(metadata) => metadata.is_dir(),
                Err(error) if error.kind() == io::ErrorKind::NotFound => false,
                Err(error) => return Err(error),
            }
        } else {
            file_type.is_dir()
        };
        entries.push(FileEntry {
            path: entry.path(),
            name: name.to_string_lossy().into_owned(),
            is_directory,
        });
    }
    entries.sort_by(|left, right| {
        right
            .is_directory
            .cmp(&left.is_directory)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
    });
    Ok(entries)
}

fn count_status(entries: &[FileEntry]) -> String {
    let folders = entries.iter().filter(|entry| entry.is_directory).count();
    let files = entries.len() - folders;
    format!("{folders} folders  ·  {files} files")
}

fn window_opacity_from_slider(value: f64) -> f64 {
    MIN_WINDOW_OPACITY + (1.0 - MIN_WINDOW_OPACITY) * value
}

unsafe fn connect_signal(
    widget: *mut c_void,
    signal_name: &str,
    callback: *const (),
    data: *mut c_void,
) {
    let signal = CString::new(signal_name).expect("signal name is valid");
    g_signal_connect_data(
        widget,
        signal.as_ptr(),
        Some(std::mem::transmute::<*const (), unsafe extern "C" fn()>(
            callback,
        )),
        data,
        ptr::null_mut(),
        0,
    );
}

unsafe fn configure_layer_shell(window: *mut c_void) -> Result<*mut c_void, String> {
    const LAYER_TOP: c_int = 2;
    const EDGE_LEFT: c_int = 0;
    const EDGE_RIGHT: c_int = 1;
    const EDGE_TOP: c_int = 2;
    const EDGE_BOTTOM: c_int = 3;
    const KEYBOARD_MODE_ON_DEMAND: c_int = 2;

    let library_name = CString::new("libgtk-layer-shell.so.0").expect("library name is valid");
    let library = libc::dlopen(library_name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
    if library.is_null() {
        let error = libc::dlerror();
        let detail = if error.is_null() {
            "unknown loader error".to_owned()
        } else {
            CStr::from_ptr(error).to_string_lossy().into_owned()
        };
        return Err(format!("GTK layer-shell could not be loaded: {detail}"));
    }

    macro_rules! layer_shell_symbol {
        ($name:literal, $kind:ty) => {{
            let name = CString::new($name).expect("symbol name is valid");
            let symbol = libc::dlsym(library, name.as_ptr());
            if symbol.is_null() {
                return Err(format!("GTK layer-shell symbol {} is unavailable", $name));
            }
            std::mem::transmute::<*mut c_void, $kind>(symbol)
        }};
    }

    type IsSupported = unsafe extern "C" fn() -> c_int;
    type InitForWindow = unsafe extern "C" fn(*mut c_void);
    type SetLayer = unsafe extern "C" fn(*mut c_void, c_int);
    type SetAnchor = unsafe extern "C" fn(*mut c_void, c_int, c_int);
    type SetMargin = unsafe extern "C" fn(*mut c_void, c_int, c_int);
    type SetKeyboardMode = unsafe extern "C" fn(*mut c_void, c_int);
    type SetExclusiveZone = unsafe extern "C" fn(*mut c_void, c_int);
    type SetNamespace = unsafe extern "C" fn(*mut c_void, *const c_char);

    let is_supported: IsSupported = layer_shell_symbol!("gtk_layer_is_supported", IsSupported);
    if is_supported() == 0 {
        return Err("the compositor does not support GTK layer-shell".to_owned());
    }
    let init_for_window: InitForWindow =
        layer_shell_symbol!("gtk_layer_init_for_window", InitForWindow);
    let set_layer: SetLayer = layer_shell_symbol!("gtk_layer_set_layer", SetLayer);
    let set_anchor: SetAnchor = layer_shell_symbol!("gtk_layer_set_anchor", SetAnchor);
    let set_margin: SetMargin = layer_shell_symbol!("gtk_layer_set_margin", SetMargin);
    let set_keyboard_mode: SetKeyboardMode =
        layer_shell_symbol!("gtk_layer_set_keyboard_mode", SetKeyboardMode);
    let set_exclusive_zone: SetExclusiveZone =
        layer_shell_symbol!("gtk_layer_set_exclusive_zone", SetExclusiveZone);
    let set_namespace: SetNamespace = layer_shell_symbol!("gtk_layer_set_namespace", SetNamespace);

    init_for_window(window);
    set_layer(window, LAYER_TOP);
    for (edge, anchored) in [
        (EDGE_LEFT, 1),
        (EDGE_RIGHT, 0),
        (EDGE_TOP, 1),
        (EDGE_BOTTOM, 0),
    ] {
        set_anchor(window, edge, anchored);
    }
    set_margin(window, EDGE_LEFT, BACKGROUND_X);
    set_margin(window, EDGE_TOP, BACKGROUND_Y);
    set_keyboard_mode(window, KEYBOARD_MODE_ON_DEMAND);
    set_exclusive_zone(window, 0);
    let namespace = CString::new("flowork-files").expect("namespace is valid");
    set_namespace(window, namespace.as_ptr());
    Ok(library)
}

unsafe fn configure_input_region(window: *mut c_void, entry_count: usize) -> Result<(), String> {
    let gdk_window = gtk_widget_get_window(window);
    if gdk_window.is_null() {
        return Err("could not access the GTK window input region".to_owned());
    }
    let region = cairo_region_create();
    if region.is_null() {
        return Err("could not create the GTK window input region".to_owned());
    }
    let mut rectangles = vec![
        cairo_rectangle_int_t {
            x: 40,
            y: 38,
            width: 22,
            height: 22,
        },
        cairo_rectangle_int_t {
            x: 64,
            y: 92,
            width: 36,
            height: 32,
        },
        cairo_rectangle_int_t {
            x: 106,
            y: 92,
            width: 36,
            height: 32,
        },
    ];
    for row in 0..entry_count.min(VISIBLE_ROWS) {
        rectangles.push(cairo_rectangle_int_t {
            x: LIST_CONTENT_X as c_int,
            y: (LIST_CONTENT_Y + row as f64 * ROW_HEIGHT) as c_int,
            width: LIST_CONTENT_WIDTH as c_int,
            height: ROW_HEIGHT as c_int,
        });
    }
    for rectangle in &rectangles {
        if cairo_region_union_rectangle(region, rectangle) != 0 {
            cairo_region_destroy(region);
            return Err("could not define the GTK window input region".to_owned());
        }
    }
    gdk_window_input_shape_combine_region(gdk_window, region, 0, 0);
    cairo_region_destroy(region);
    Ok(())
}

unsafe extern "C" fn on_draw(_widget: *mut c_void, cr: *mut c_void, data: *mut c_void) -> c_int {
    if cr.is_null() || data.is_null() {
        return 0;
    }
    let state = &*(data as *const FloworkFilesState);
    cairo_set_operator(cr, CAIRO_OPERATOR_CLEAR);
    cairo_paint(cr);
    cairo_set_operator(cr, CAIRO_OPERATOR_OVER);
    cairo_save(cr);
    cairo_scale(
        cr,
        WINDOW_WIDTH as f64 / cairo_image_surface_get_width(state.background) as f64,
        WINDOW_HEIGHT as f64 / cairo_image_surface_get_height(state.background) as f64,
    );
    cairo_set_source_surface(cr, state.background, 0.0, 0.0);
    cairo_paint(cr);
    cairo_restore(cr);
    draw_interface(cr, state);
    1
}

unsafe fn draw_interface(cr: *mut c_void, state: &FloworkFilesState) {
    draw_rounded_rect(cr, 52.0, 90.0, 962.0, 38.0, 8.0);
    cairo_set_source_rgba(cr, 0.015, 0.04, 0.075, 0.24);
    cairo_fill(cr);
    draw_button(cr, 64.0, 93.0, 36.0, 32.0);
    draw_up_icon(cr, 82.0, 109.0);
    draw_button(cr, 106.0, 93.0, 36.0, 32.0);
    draw_home_icon(cr, 124.0, 109.0);
    draw_text(
        cr,
        &state.current_path.to_string_lossy(),
        154.0,
        114.0,
        12.0,
        false,
    );

    draw_rounded_rect(cr, LIST_X, LIST_Y, LIST_WIDTH, LIST_HEIGHT, 13.0);
    cairo_set_source_rgba(cr, 0.015, 0.04, 0.075, 0.34);
    cairo_fill_preserve(cr);
    cairo_set_source_rgba(cr, 0.9, 0.96, 1.0, 0.16);
    cairo_set_line_width(cr, 1.0);
    cairo_stroke(cr);

    cairo_save(cr);
    cairo_rectangle(
        cr,
        LIST_CONTENT_X,
        LIST_CONTENT_Y,
        LIST_CONTENT_WIDTH,
        LIST_CONTENT_HEIGHT,
    );
    cairo_clip(cr);
    let visible_end = (state.scroll_offset + VISIBLE_ROWS).min(state.entries.len());
    for index in state.scroll_offset..visible_end {
        let row = index - state.scroll_offset;
        let y = LIST_CONTENT_Y + row as f64 * ROW_HEIGHT;
        if state.selected_index == Some(index) {
            draw_rounded_rect(cr, 70.0, y + 2.0, 914.0, 36.0, 8.0);
            cairo_set_source_rgba(cr, 0.28, 0.57, 0.82, 0.34);
            cairo_fill(cr);
        }
        if state.entries[index].is_directory {
            draw_folder_icon(cr, 82.0, y + 11.0);
        } else {
            draw_file_icon(cr, 82.0, y + 10.0);
        }
        draw_text(cr, &state.entries[index].name, 112.0, y + 26.0, 14.0, false);
        cairo_set_source_rgba(cr, 0.9, 0.96, 1.0, 0.08);
        cairo_set_line_width(cr, 1.0);
        cairo_move_to(cr, 80.0, y + ROW_HEIGHT);
        cairo_line_to(cr, 982.0, y + ROW_HEIGHT);
        cairo_stroke(cr);
    }
    if state.entries.is_empty() {
        draw_centered_text(
            cr,
            "This folder is empty",
            LIST_X + LIST_WIDTH / 2.0,
            LIST_Y + LIST_HEIGHT / 2.0,
            15.0,
            false,
        );
    }
    cairo_restore(cr);

    draw_scrollbar(cr, state);
    draw_centered_text(cr, &state.status, 533.0, 614.0, 12.0, false);
}

unsafe fn draw_button(cr: *mut c_void, x: f64, y: f64, width: f64, height: f64) {
    draw_rounded_rect(cr, x, y, width, height, 8.0);
    cairo_set_source_rgba(cr, 0.025, 0.06, 0.1, 0.20);
    cairo_fill_preserve(cr);
    cairo_set_source_rgba(cr, 0.9, 0.96, 1.0, 0.22);
    cairo_set_line_width(cr, 1.0);
    cairo_stroke(cr);
}

unsafe fn draw_up_icon(cr: *mut c_void, center_x: f64, center_y: f64) {
    cairo_set_source_rgba(cr, 0.95, 0.98, 1.0, 0.95);
    cairo_set_line_width(cr, 2.0);
    cairo_set_line_cap(cr, CAIRO_LINE_CAP_ROUND);
    cairo_move_to(cr, center_x, center_y + 8.0);
    cairo_line_to(cr, center_x, center_y - 8.0);
    cairo_move_to(cr, center_x - 6.0, center_y - 2.0);
    cairo_line_to(cr, center_x, center_y - 8.0);
    cairo_line_to(cr, center_x + 6.0, center_y - 2.0);
    cairo_stroke(cr);
}

unsafe fn draw_home_icon(cr: *mut c_void, center_x: f64, center_y: f64) {
    cairo_set_source_rgba(cr, 0.95, 0.98, 1.0, 0.95);
    cairo_set_line_width(cr, 1.8);
    cairo_set_line_cap(cr, CAIRO_LINE_CAP_ROUND);
    cairo_move_to(cr, center_x - 8.0, center_y - 1.0);
    cairo_line_to(cr, center_x, center_y - 8.0);
    cairo_line_to(cr, center_x + 8.0, center_y - 1.0);
    cairo_line_to(cr, center_x + 6.0, center_y - 1.0);
    cairo_line_to(cr, center_x + 6.0, center_y + 7.0);
    cairo_line_to(cr, center_x - 6.0, center_y + 7.0);
    cairo_line_to(cr, center_x - 6.0, center_y - 1.0);
    cairo_stroke(cr);
}

unsafe fn draw_folder_icon(cr: *mut c_void, x: f64, y: f64) {
    cairo_new_path(cr);
    cairo_move_to(cr, x, y + 3.0);
    cairo_line_to(cr, x + 7.0, y + 3.0);
    cairo_line_to(cr, x + 11.0, y + 7.0);
    cairo_line_to(cr, x + 23.0, y + 7.0);
    cairo_line_to(cr, x + 23.0, y + 19.0);
    cairo_line_to(cr, x, y + 19.0);
    cairo_close_path(cr);
    cairo_set_source_rgba(cr, 0.23, 0.71, 0.91, 0.92);
    cairo_fill_preserve(cr);
    cairo_set_source_rgba(cr, 0.84, 0.95, 1.0, 0.85);
    cairo_set_line_width(cr, 1.0);
    cairo_stroke(cr);
}

unsafe fn draw_file_icon(cr: *mut c_void, x: f64, y: f64) {
    cairo_new_path(cr);
    cairo_move_to(cr, x + 4.0, y);
    cairo_line_to(cr, x + 15.0, y);
    cairo_line_to(cr, x + 21.0, y + 6.0);
    cairo_line_to(cr, x + 21.0, y + 20.0);
    cairo_line_to(cr, x + 4.0, y + 20.0);
    cairo_close_path(cr);
    cairo_set_source_rgba(cr, 0.87, 0.93, 0.99, 0.18);
    cairo_fill_preserve(cr);
    cairo_set_source_rgba(cr, 0.86, 0.94, 1.0, 0.84);
    cairo_set_line_width(cr, 1.0);
    cairo_stroke(cr);
}

unsafe fn draw_scrollbar(cr: *mut c_void, state: &FloworkFilesState) {
    if state.entries.len() <= VISIBLE_ROWS {
        return;
    }
    let track_y = LIST_CONTENT_Y + 4.0;
    let track_height = LIST_CONTENT_HEIGHT - 8.0;
    let thumb_height = (track_height * VISIBLE_ROWS as f64 / state.entries.len() as f64).max(28.0);
    let max_offset = state.entries.len().saturating_sub(VISIBLE_ROWS);
    let thumb_y =
        track_y + (track_height - thumb_height) * state.scroll_offset as f64 / max_offset as f64;
    draw_rounded_rect(cr, 990.0, track_y, 6.0, track_height, 3.0);
    cairo_set_source_rgba(cr, 0.85, 0.93, 1.0, 0.14);
    cairo_fill(cr);
    draw_rounded_rect(cr, 990.0, thumb_y, 6.0, thumb_height, 3.0);
    cairo_set_source_rgba(cr, 0.85, 0.93, 1.0, 0.42);
    cairo_fill(cr);
}

unsafe fn draw_rounded_rect(cr: *mut c_void, x: f64, y: f64, width: f64, height: f64, radius: f64) {
    let r = radius.min(width / 2.0).min(height / 2.0);
    cairo_new_path(cr);
    cairo_move_to(cr, x + r, y);
    cairo_line_to(cr, x + width - r, y);
    cairo_curve_to(cr, x + width, y, x + width, y, x + width, y + r);
    cairo_line_to(cr, x + width, y + height - r);
    cairo_curve_to(
        cr,
        x + width,
        y + height,
        x + width,
        y + height,
        x + width - r,
        y + height,
    );
    cairo_line_to(cr, x + r, y + height);
    cairo_curve_to(cr, x, y + height, x, y + height, x, y + height - r);
    cairo_line_to(cr, x, y + r);
    cairo_curve_to(cr, x, y, x, y, x + r, y);
    cairo_close_path(cr);
}

unsafe fn draw_text(cr: *mut c_void, text: &str, x: f64, y: f64, size: f64, bold: bool) {
    let font = CString::new("Sans").expect("font name is valid");
    let text = CString::new(text).expect("display text contains no NUL bytes");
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
    cairo_set_font_size(cr, size);
    cairo_set_source_rgba(cr, 0.95, 0.98, 1.0, 0.96);
    cairo_move_to(cr, x, y);
    cairo_show_text(cr, text.as_ptr());
}

unsafe fn draw_centered_text(
    cr: *mut c_void,
    text: &str,
    center_x: f64,
    y: f64,
    size: f64,
    bold: bool,
) {
    let font = CString::new("Sans").expect("font name is valid");
    let text_c = CString::new(text).expect("display text contains no NUL bytes");
    let mut extents = cairo_text_extents_t {
        x_bearing: 0.0,
        y_bearing: 0.0,
        width: 0.0,
        height: 0.0,
        x_advance: 0.0,
        y_advance: 0.0,
    };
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
    cairo_set_font_size(cr, size);
    cairo_text_extents(cr, text_c.as_ptr(), &mut extents);
    cairo_set_source_rgba(cr, 0.95, 0.98, 1.0, 0.96);
    cairo_move_to(cr, center_x - extents.width / 2.0 - extents.x_bearing, y);
    cairo_show_text(cr, text_c.as_ptr());
}

unsafe extern "C" fn on_button_press(
    widget: *mut c_void,
    event: *mut GdkEventButton,
    data: *mut c_void,
) -> c_int {
    if event.is_null() || data.is_null() {
        return 0;
    }
    let event = &*event;
    if event.button != 1 || (event.r#type != GDK_BUTTON_PRESS && event.r#type != GDK_2BUTTON_PRESS)
    {
        return 0;
    }
    let state = &mut *(data as *mut FloworkFilesState);
    let (x, y) = (event.x, event.y);
    if event.r#type == GDK_BUTTON_PRESS {
        if (40.0..=62.0).contains(&x) && (38.0..=60.0).contains(&y) {
            gtk_widget_destroy(widget);
            return 1;
        }
        if (64.0..=100.0).contains(&x) && (92.0..=124.0).contains(&y) {
            navigate_parent(state);
            gtk_widget_queue_draw(widget);
            return 1;
        }
        if (106.0..=142.0).contains(&x) && (92.0..=124.0).contains(&y) {
            navigate_home(state);
            gtk_widget_queue_draw(widget);
            return 1;
        }
    }
    if x < LIST_CONTENT_X
        || x > LIST_CONTENT_X + LIST_CONTENT_WIDTH
        || y < LIST_CONTENT_Y
        || y > LIST_CONTENT_Y + LIST_CONTENT_HEIGHT
    {
        return 0;
    }
    let row = ((y - LIST_CONTENT_Y) / ROW_HEIGHT) as usize;
    let index = state.scroll_offset + row;
    if index >= state.entries.len() {
        return 0;
    }
    if event.r#type == GDK_2BUTTON_PRESS {
        activate_entry(state, index);
    } else {
        state.selected_index = Some(index);
    }
    gtk_widget_queue_draw(widget);
    1
}

unsafe extern "C" fn on_scroll(
    widget: *mut c_void,
    event: *mut GdkEventScroll,
    data: *mut c_void,
) -> c_int {
    if event.is_null() || data.is_null() {
        return 0;
    }
    let event = &*event;
    let state = &mut *(data as *mut FloworkFilesState);
    let max_offset = state.entries.len().saturating_sub(VISIBLE_ROWS);
    match event.direction {
        GDK_SCROLL_UP => state.scroll_offset = state.scroll_offset.saturating_sub(3),
        GDK_SCROLL_DOWN => state.scroll_offset = (state.scroll_offset + 3).min(max_offset),
        GDK_SCROLL_SMOOTH if event.delta_y < 0.0 => {
            state.scroll_offset = state.scroll_offset.saturating_sub(1)
        }
        GDK_SCROLL_SMOOTH if event.delta_y > 0.0 => {
            state.scroll_offset = (state.scroll_offset + 1).min(max_offset)
        }
        _ => return 0,
    }
    gtk_widget_queue_draw(widget);
    1
}

unsafe extern "C" fn on_key_press(
    widget: *mut c_void,
    event: *mut GdkEventKey,
    data: *mut c_void,
) -> c_int {
    if event.is_null() || data.is_null() {
        return 0;
    }
    let event = &*event;
    let state = &mut *(data as *mut FloworkFilesState);
    if event.keyval == GDK_KEY_ESCAPE {
        gtk_widget_destroy(widget);
        return 1;
    }
    if event.keyval == GDK_KEY_UP && event.state & GDK_MOD1_MASK != 0 {
        navigate_parent(state);
        gtk_widget_queue_draw(widget);
        return 1;
    }
    if event.keyval == GDK_KEY_UP {
        move_selection(state, -1);
        gtk_widget_queue_draw(widget);
        return 1;
    }
    if event.keyval == GDK_KEY_DOWN {
        move_selection(state, 1);
        gtk_widget_queue_draw(widget);
        return 1;
    }
    if event.keyval == GDK_KEY_RETURN || event.keyval == GDK_KEY_KP_ENTER {
        if let Some(index) = state.selected_index {
            activate_entry(state, index);
            gtk_widget_queue_draw(widget);
            return 1;
        }
    }
    if (event.keyval == b'h' as u32 || event.keyval == b'H' as u32)
        && event.state & GDK_MOD1_MASK != 0
    {
        navigate_home(state);
        gtk_widget_queue_draw(widget);
        return 1;
    }
    0
}

fn move_selection(state: &mut FloworkFilesState, step: isize) {
    if state.entries.is_empty() {
        return;
    }
    let current = state.selected_index.unwrap_or(0) as isize;
    let next = (current + step).clamp(0, state.entries.len() as isize - 1) as usize;
    state.selected_index = Some(next);
    if next < state.scroll_offset {
        state.scroll_offset = next;
    } else if next >= state.scroll_offset + VISIBLE_ROWS {
        state.scroll_offset = next + 1 - VISIBLE_ROWS;
    }
}

fn navigate_home(state: &mut FloworkFilesState) {
    match home_directory().and_then(|path| navigate(state, &path)) {
        Ok(()) => {}
        Err(error) => state.status = format!("Error: {error}"),
    }
}

fn navigate_parent(state: &mut FloworkFilesState) {
    let Some(parent) = state.current_path.parent().map(Path::to_path_buf) else {
        return;
    };
    if parent == state.current_path {
        return;
    }
    if let Err(error) = navigate(state, &parent) {
        state.status = format!("Error: {error}");
    }
}

fn navigate(state: &mut FloworkFilesState, path: &Path) -> Result<(), String> {
    let resolved = fs::canonicalize(path)
        .map_err(|error| format!("cannot access {}: {error}", path.display()))?;
    if !resolved.is_dir() {
        return Err(format!("not a folder: {}", resolved.display()));
    }
    let entries = list_directory(&resolved)
        .map_err(|error| format!("cannot read {}: {error}", resolved.display()))?;
    state.current_path = resolved;
    state.status = count_status(&entries);
    state.entries = entries;
    state.selected_index = None;
    state.scroll_offset = 0;
    Ok(())
}

fn activate_entry(state: &mut FloworkFilesState, index: usize) {
    let Some(entry) = state.entries.get(index) else {
        return;
    };
    let path = entry.path.clone();
    if entry.is_directory {
        if let Err(error) = navigate(state, &path) {
            state.status = format!("Error: {error}");
        }
    } else {
        match Command::new("gio").arg("open").arg(&path).spawn() {
            Ok(_) => {}
            Err(error) => state.status = format!("Cannot open {}: {error}", path.display()),
        }
    }
}

unsafe extern "C" fn on_destroy(_widget: *mut c_void, data: *mut c_void) {
    if !data.is_null() {
        let state = Box::from_raw(data as *mut FloworkFilesState);
        if state.opacity_refresh_source != 0 {
            g_source_remove(state.opacity_refresh_source);
        }
        cairo_surface_destroy(state.background);
    }
    gtk_main_quit();
}

unsafe extern "C" fn on_opacity_refresh(data: *mut c_void) -> c_int {
    if data.is_null() {
        return 0;
    }
    let state = &mut *(data as *mut FloworkFilesState);
    let opacity = match shared_settings::read_file_manager_opacity(
        &state.opacity_settings_path,
        &state.wallpaper_contrast_settings_path,
    ) {
        Ok(opacity) => {
            state.last_opacity_error = None;
            opacity
        }
        Err(error) => {
            if state.last_opacity_error.as_deref() != Some(error.as_str()) {
                let message = format!("Could not refresh File Manager transparency: {error}");
                eprintln!("Flowork Files: {message}");
                notify_error(&message);
                state.last_opacity_error = Some(error);
            }
            return 1;
        }
    };
    if (opacity - state.file_manager_opacity).abs() > f64::EPSILON {
        state.file_manager_opacity = opacity;
        gtk_widget_set_opacity(state.window, window_opacity_from_slider(opacity));
    }
    1
}

fn notify_error(message: &str) {
    match Command::new("notify-send")
        .args(["Flowork Files", message])
        .status()
    {
        Ok(status) if status.success() => {}
        Ok(status) => eprintln!("notify-send exited with status {status}"),
        Err(error) => eprintln!("could not show error notification: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::{list_directory, resolve_location, window_opacity_from_slider, MIN_WINDOW_OPACITY};
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temporary_directory() -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock should be after Unix epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "flowork-files-test-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("test directory should be created");
        path
    }

    #[test]
    fn lists_visible_folders_before_files() {
        let root = temporary_directory();
        fs::create_dir(root.join("zeta")).expect("folder should be created");
        fs::create_dir(root.join("Alpha")).expect("folder should be created");
        fs::write(root.join("z.txt"), "z").expect("file should be created");
        fs::write(root.join("A.txt"), "a").expect("file should be created");
        fs::write(root.join(".private"), "hidden").expect("hidden file should be created");

        let entries = list_directory(&root).expect("directory should list");
        let names = entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, ["Alpha", "zeta", "A.txt", "z.txt"]);
        fs::remove_dir_all(root).expect("test directory should be removed");
    }

    #[test]
    fn file_locations_open_the_parent_folder() {
        let root = temporary_directory();
        let file = root.join("document.txt");
        fs::write(&file, "content").expect("file should be created");
        let resolved = resolve_location(Some(file.to_str().expect("path is UTF-8")))
            .expect("file location should resolve");
        assert_eq!(resolved, root);
        fs::remove_dir_all(root).expect("test directory should be removed");
    }

    #[test]
    fn wallpaper_slider_controls_file_manager_opacity_without_hiding_it() {
        assert_eq!(window_opacity_from_slider(0.0), MIN_WINDOW_OPACITY);
        assert_eq!(window_opacity_from_slider(1.0), 1.0);
        assert!(window_opacity_from_slider(0.5) < 1.0);
    }
}
