#![allow(non_camel_case_types)]

mod app_grid_widget;
mod chrome_profile_widget;
mod crypto_prices_widget;
mod desktop_scene;
mod digital_clock_widget;
mod ffi;
mod focus_timer_widget;
mod folder_shortcuts_widget;
mod github_trending_widget;
mod music_widget;
mod network_widget;
mod storage_widget;
mod system_stats_widget;
mod tengah_scene;
mod top_process_widget;
mod wallpaper_widget;
mod weather_widget;
mod widget_geometry;

use ffi::*;
use std::ffi::{c_char, c_int, c_void, CStr, CString, OsString};
use std::os::unix::ffi::OsStringExt;
use std::process::Command;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::thread;

const FLOWORK_LAUNCHER: &str = "/opt/floworkos/bin/flowork-launch";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DockAction {
    Screenshot,
    SplitVocals,
    SpeedTo59Seconds,
    VocalBassMastering,
    SplitPlaylist,
    RenderMusicVideo,
    CoverGenerator,
    Cleaner,
    PowerMenu,
    ShutdownTimer,
    Shutdown,
    Restart,
    Volume,
    Network,
}

fn dock_action_for_layer(hover_id: usize) -> Option<DockAction> {
    match hover_id {
        9 => Some(DockAction::Screenshot),
        10 => Some(DockAction::SplitVocals),
        11 => Some(DockAction::SpeedTo59Seconds),
        12 => Some(DockAction::VocalBassMastering),
        13 => Some(DockAction::SplitPlaylist),
        14 => Some(DockAction::RenderMusicVideo),
        15 => Some(DockAction::CoverGenerator),
        16 => Some(DockAction::Cleaner),
        18 => Some(DockAction::PowerMenu),
        19 => Some(DockAction::ShutdownTimer),
        20 => Some(DockAction::Shutdown),
        21 => Some(DockAction::Restart),
        22 => Some(DockAction::Volume),
        23 => Some(DockAction::Network),
        _ => None,
    }
}

struct DesktopState {
    screen_w: i32,
    screen_h: i32,
    hovered_tengah_layer: Option<usize>,
    crypto_prices_widget: crypto_prices_widget::CryptoPricesWidget,
    network_widget: network_widget::NetworkWidget,
    focus_timer_widget: focus_timer_widget::FocusTimerWidget,
    weather_widget: weather_widget::WeatherWidget,
    storage_widget: storage_widget::StorageWidget,
    digital_clock_widget: digital_clock_widget::DigitalClockWidget,
    folder_shortcuts_widget: folder_shortcuts_widget::FolderShortcutsWidget,
    app_grid_widget: app_grid_widget::AppGridWidget,
    github_trending_widget: github_trending_widget::GithubTrendingWidget,
    music_widget: music_widget::MusicWidget,
    system_stats_widget: system_stats_widget::SystemStatsWidget,
    top_process_widget: top_process_widget::TopProcessWidget,
    wallpaper_widget: wallpaper_widget::WallpaperWidget,
    chrome_profile_widget: chrome_profile_widget::ChromeProfileWidget,
    input_region_initialized: bool,
}

static mut GLOBAL_STATE: *mut DesktopState = ptr::null_mut();
static NATIVE_WAYLAND: AtomicBool = AtomicBool::new(false);
static INPUT_REGION_ERROR_REPORTED: OnceLock<()> = OnceLock::new();

fn report_input_region_error(message: &'static str) {
    let _ = INPUT_REGION_ERROR_REPORTED.get_or_init(|| eprintln!("{message}"));
}

fn pointer_event_coordinates(x: f64, y: f64, x_root: f64, y_root: f64) -> (f64, f64) {
    if NATIVE_WAYLAND.load(Ordering::SeqCst) {
        (x, y)
    } else {
        (x_root, y_root)
    }
}

unsafe extern "C" fn on_draw(widget: *mut c_void, cr: *mut c_void, _data: *mut c_void) -> c_int {
    if GLOBAL_STATE.is_null() {
        return 0;
    }
    let state = &*GLOBAL_STATE;
    cairo_set_operator(cr, CAIRO_OPERATOR_CLEAR);
    cairo_paint(cr);
    cairo_set_operator(cr, CAIRO_OPERATOR_OVER);

    let mut window_x = 0;
    let mut window_y = 0;
    gtk_window_get_position(widget, &mut window_x, &mut window_y);
    cairo_save(cr);
    cairo_translate(cr, -(window_x as f64), -(window_y as f64));
    state.wallpaper_widget.draw_wallpaper_tint(cr);
    let (left, top, right, bottom) = state
        .network_widget
        .screen_bounds(state.screen_w, state.screen_h);
    let (focus_left, focus_top, focus_right, focus_bottom) = state
        .focus_timer_widget
        .screen_bounds(state.screen_w, state.screen_h);
    let (weather_left, weather_top, weather_right, weather_bottom) = state
        .weather_widget
        .screen_bounds(state.screen_w, state.screen_h);
    let (storage_left, storage_top, storage_right, storage_bottom) = state
        .storage_widget
        .screen_bounds(state.screen_w, state.screen_h);
    let mut clip_left = 0.0;
    let mut clip_top = 0.0;
    let mut clip_right = 0.0;
    let mut clip_bottom = 0.0;
    cairo_clip_extents(
        cr,
        &mut clip_left,
        &mut clip_top,
        &mut clip_right,
        &mut clip_bottom,
    );
    let network_only_redraw = clip_left >= left - 1.0
        && clip_top >= top - 1.0
        && clip_right <= right + 1.0
        && clip_bottom <= bottom + 1.0;
    let focus_timer_only_redraw = clip_left >= focus_left - 1.0
        && clip_top >= focus_top - 1.0
        && clip_right <= focus_right + 1.0
        && clip_bottom <= focus_bottom + 1.0;
    let weather_only_redraw = clip_left >= weather_left - 1.0
        && clip_top >= weather_top - 1.0
        && clip_right <= weather_right + 1.0
        && clip_bottom <= weather_bottom + 1.0;
    let storage_only_redraw = clip_left >= storage_left - 1.0
        && clip_top >= storage_top - 1.0
        && clip_right <= storage_right + 1.0
        && clip_bottom <= storage_bottom + 1.0;
    let isolated_widget_redraw = network_only_redraw
        || focus_timer_only_redraw
        || weather_only_redraw
        || storage_only_redraw;
    if !isolated_widget_redraw {
        state
            .system_stats_widget
            .draw(cr, state.screen_w, state.screen_h);
        state
            .top_process_widget
            .draw(cr, state.screen_w, state.screen_h);
        state
            .digital_clock_widget
            .draw(cr, state.screen_w, state.screen_h);
        state
            .github_trending_widget
            .draw(cr, state.screen_w, state.screen_h);
        state
            .crypto_prices_widget
            .draw(cr, state.screen_w, state.screen_h);
        state
            .network_widget
            .draw(cr, state.screen_w, state.screen_h);
        state
            .focus_timer_widget
            .draw(cr, state.screen_w, state.screen_h);
        state
            .weather_widget
            .draw(cr, state.screen_w, state.screen_h);
        state
            .storage_widget
            .draw(cr, state.screen_w, state.screen_h);
        desktop_scene::draw_scene_layers(
            cr,
            state.screen_w,
            state.screen_h,
            state.hovered_tengah_layer,
        );
        state.app_grid_widget.draw(
            cr,
            state.screen_w,
            state.screen_h,
            &state.chrome_profile_widget,
        );
        state
            .folder_shortcuts_widget
            .draw(cr, state.screen_w, state.screen_h);
        state.music_widget.draw(cr, state.screen_w, state.screen_h);
        state
            .wallpaper_widget
            .draw(cr, state.screen_w, state.screen_h);
        state
            .chrome_profile_widget
            .draw(cr, state.screen_w, state.screen_h);
    } else if network_only_redraw {
        state
            .network_widget
            .draw(cr, state.screen_w, state.screen_h);
    } else if focus_timer_only_redraw {
        state
            .focus_timer_widget
            .draw(cr, state.screen_w, state.screen_h);
    } else if weather_only_redraw {
        state
            .weather_widget
            .draw(cr, state.screen_w, state.screen_h);
    } else if storage_only_redraw {
        state
            .storage_widget
            .draw(cr, state.screen_w, state.screen_h);
        desktop_scene::draw_scene_layers(
            cr,
            state.screen_w,
            state.screen_h,
            state.hovered_tengah_layer,
        );
    }
    cairo_restore(cr);
    0
}

unsafe extern "C" fn on_pointer_motion(
    widget: *mut c_void,
    event: *mut GdkEventMotion,
    _data: *mut c_void,
) -> c_int {
    if event.is_null() || GLOBAL_STATE.is_null() {
        return 0;
    }
    let event = *event;
    let (x, y) = pointer_event_coordinates(event.x, event.y, event.x_root, event.y_root);
    let state = &mut *GLOBAL_STATE;
    let hovered = tengah_scene::hover_target(x, y, state.screen_w, state.screen_h);
    let layer_changed = state.hovered_tengah_layer != hovered;
    state.hovered_tengah_layer = hovered;
    let (music_changed, layout_changed) =
        match state
            .music_widget
            .pointer_motion(x, y, state.screen_w, state.screen_h)
        {
            Ok(result) => result,
            Err(error) => {
                report_dock_error(&format!("Music player widget: {error}"));
                gtk_widget_queue_draw(widget);
                return 1;
            }
        };
    let (stats_changed, _) =
        state
            .system_stats_widget
            .pointer_motion(x, y, state.screen_w, state.screen_h);
    let (focus_changed, focus_layout_changed) =
        state
            .focus_timer_widget
            .pointer_motion(x, y, state.screen_w, state.screen_h);
    let folders_changed =
        state
            .folder_shortcuts_widget
            .pointer_motion(x, y, state.screen_w, state.screen_h);
    let trending_changed =
        state
            .github_trending_widget
            .pointer_motion(x, y, state.screen_w, state.screen_h);
    let (wallpaper_changed, wallpaper_layout_changed) =
        state
            .wallpaper_widget
            .pointer_motion(x, y, state.screen_w, state.screen_h);
    let profile_changed =
        state
            .chrome_profile_widget
            .pointer_motion(x, y, state.screen_w, state.screen_h);
    if (layout_changed || focus_layout_changed || wallpaper_layout_changed)
        && state.input_region_initialized
    {
        state.input_region_initialized = configure_desktop_overlay_input_region(
            widget,
            state.screen_w,
            state.screen_h,
            &state.wallpaper_widget,
            &state.chrome_profile_widget,
            &state.focus_timer_widget,
            &state.folder_shortcuts_widget,
            &state.github_trending_widget,
            &state.music_widget,
            &state.system_stats_widget,
        );
    }
    if layer_changed
        || music_changed
        || stats_changed
        || focus_changed
        || folders_changed
        || trending_changed
        || wallpaper_changed
        || profile_changed
    {
        gtk_widget_queue_draw(widget);
    }
    1
}

unsafe extern "C" fn on_pointer_leave(
    widget: *mut c_void,
    _event: *mut c_void,
    _data: *mut c_void,
) -> c_int {
    if GLOBAL_STATE.is_null() {
        return 0;
    }
    let state = &mut *GLOBAL_STATE;
    let layer_changed = state.hovered_tengah_layer.take().is_some();
    let wallpaper_changed = state.wallpaper_widget.pointer_leave();
    let profile_changed = state.chrome_profile_widget.pointer_leave();
    let music_changed = state.music_widget.pointer_leave();
    let stats_changed = state.system_stats_widget.pointer_leave();
    let focus_timer_changed = state.focus_timer_widget.pointer_leave();
    let folders_changed = state.folder_shortcuts_widget.pointer_leave();
    let trending_changed = state.github_trending_widget.pointer_leave();
    if layer_changed
        || wallpaper_changed
        || music_changed
        || stats_changed
        || focus_timer_changed
        || folders_changed
        || trending_changed
        || profile_changed
    {
        gtk_widget_queue_draw(widget);
    }
    1
}

unsafe extern "C" fn on_pointer_button_press(
    widget: *mut c_void,
    event: *mut GdkEventButton,
    _data: *mut c_void,
) -> c_int {
    if event.is_null() || GLOBAL_STATE.is_null() {
        return 0;
    }
    let event = *event;
    if event.button != 1 && event.button != 3 {
        return 0;
    }
    let (x, y) = pointer_event_coordinates(event.x, event.y, event.x_root, event.y_root);
    let state = &mut *GLOBAL_STATE;
    if state
        .chrome_profile_widget
        .pointer_press(event.button, x, y, state.screen_w, state.screen_h)
    {
        gtk_widget_queue_draw(widget);
        return 1;
    }
    if let Some(slot) = tengah_scene::hover_target(x, y, state.screen_w, state.screen_h)
        .and_then(app_grid_widget::slot_for_hover_id)
    {
        match state.app_grid_widget.pointer_press(
            event.button,
            slot,
            &mut state.chrome_profile_widget,
        ) {
            Ok(true) => {
                gtk_widget_queue_draw(widget);
                return 1;
            }
            Ok(false) => {}
            Err(error) => {
                report_dock_error(&format!("Application grid widget: {error}"));
                gtk_widget_queue_draw(widget);
                return 1;
            }
        }
    }
    match state
        .wallpaper_widget
        .pointer_press(event.button, x, y, state.screen_w, state.screen_h)
    {
        Ok((true, layout_changed)) => {
            if layout_changed && state.input_region_initialized {
                state.input_region_initialized = configure_desktop_overlay_input_region(
                    widget,
                    state.screen_w,
                    state.screen_h,
                    &state.wallpaper_widget,
                    &state.chrome_profile_widget,
                    &state.focus_timer_widget,
                    &state.folder_shortcuts_widget,
                    &state.github_trending_widget,
                    &state.music_widget,
                    &state.system_stats_widget,
                );
            }
            gtk_widget_queue_draw(widget);
            return 1;
        }
        Ok((false, _)) => {}
        Err(error) => {
            report_dock_error(&format!("Wallpaper widget: {error}"));
            gtk_widget_queue_draw(widget);
            return 1;
        }
    }
    match state
        .focus_timer_widget
        .pointer_press(event.button, x, y, state.screen_w, state.screen_h)
    {
        Ok((true, layout_changed)) => {
            if layout_changed && state.input_region_initialized {
                state.input_region_initialized = configure_desktop_overlay_input_region(
                    widget,
                    state.screen_w,
                    state.screen_h,
                    &state.wallpaper_widget,
                    &state.chrome_profile_widget,
                    &state.focus_timer_widget,
                    &state.folder_shortcuts_widget,
                    &state.github_trending_widget,
                    &state.music_widget,
                    &state.system_stats_widget,
                );
            }
            gtk_widget_queue_draw(widget);
            return 1;
        }
        Ok((false, _)) => {}
        Err(error) => {
            report_dock_error(&format!("Focus timer widget: {error}"));
            gtk_widget_queue_draw(widget);
            return 1;
        }
    }
    match state.github_trending_widget.pointer_press(
        event.button,
        x,
        y,
        state.screen_w,
        state.screen_h,
    ) {
        Ok(true) => {
            gtk_widget_queue_draw(widget);
            return 1;
        }
        Ok(false) => {}
        Err(error) => {
            report_dock_error(&format!("GitHub Trending widget: {error}"));
            gtk_widget_queue_draw(widget);
            return 1;
        }
    }
    match state
        .music_widget
        .pointer_press(event.button, x, y, state.screen_w, state.screen_h)
    {
        Ok((true, layout_changed)) => {
            if layout_changed && state.input_region_initialized {
                state.input_region_initialized = configure_desktop_overlay_input_region(
                    widget,
                    state.screen_w,
                    state.screen_h,
                    &state.wallpaper_widget,
                    &state.chrome_profile_widget,
                    &state.focus_timer_widget,
                    &state.folder_shortcuts_widget,
                    &state.github_trending_widget,
                    &state.music_widget,
                    &state.system_stats_widget,
                );
            }
            gtk_widget_queue_draw(widget);
            return 1;
        }
        Ok((false, _)) => {}
        Err(error) => {
            report_dock_error(&format!("Music player widget: {error}"));
            gtk_widget_queue_draw(widget);
            return 1;
        }
    }
    match state.folder_shortcuts_widget.pointer_press(
        event.button,
        x,
        y,
        state.screen_w,
        state.screen_h,
    ) {
        Ok(true) => {
            gtk_widget_queue_draw(widget);
            return 1;
        }
        Ok(false) => {}
        Err(error) => {
            report_dock_error(&format!("Folder shortcuts widget: {error}"));
            gtk_widget_queue_draw(widget);
            return 1;
        }
    }
    if event.button != 1 {
        return 0;
    }
    if let Some(action) = tengah_scene::hover_target(x, y, state.screen_w, state.screen_h)
        .and_then(dock_action_for_layer)
    {
        launch_dock_action(action);
        return 1;
    }
    0
}

unsafe extern "C" fn on_pointer_button_release(
    widget: *mut c_void,
    event: *mut GdkEventButton,
    _data: *mut c_void,
) -> c_int {
    if event.is_null() || GLOBAL_STATE.is_null() {
        return 0;
    }
    if (*event).button != 1 {
        return 0;
    }
    let state = &mut *GLOBAL_STATE;
    let profile_result = state.chrome_profile_widget.pointer_release();
    let wallpaper_result = state.wallpaper_widget.pointer_release();
    let focus_timer_result = state.focus_timer_widget.pointer_release();
    let music_result = state.music_widget.pointer_release();
    let mut handled = false;
    match profile_result {
        Ok(changed) => handled |= changed,
        Err(error) => {
            report_dock_error(&format!("Chrome profile widget: {error}"));
            handled = true;
        }
    }
    match wallpaper_result {
        Ok(changed) => handled |= changed,
        Err(error) => {
            report_dock_error(&format!("Wallpaper widget: {error}"));
            handled = true;
        }
    }
    match focus_timer_result {
        Ok(changed) => handled |= changed,
        Err(error) => {
            report_dock_error(&format!("Focus timer widget: {error}"));
            handled = true;
        }
    }
    match music_result {
        Ok(changed) => handled |= changed,
        Err(error) => {
            report_dock_error(&format!("Music player widget: {error}"));
            handled = true;
        }
    }
    if handled {
        gtk_widget_queue_draw(widget);
    }
    handled as c_int
}

fn launch_dock_action(action: DockAction) {
    match action {
        DockAction::Screenshot => launch_dock_tool(
            "flowork-screenshot",
            &[
                OsString::from("--niri"),
                OsString::from("--ignore-launch-click"),
            ],
        ),
        DockAction::SplitVocals => launch_audio_transformer("split-stem"),
        DockAction::SpeedTo59Seconds => launch_audio_transformer("speed-59s"),
        DockAction::VocalBassMastering => launch_dock_tool("flowork-audio-mastering-rs", &[]),
        DockAction::SplitPlaylist => launch_dock_tool("flowork-track-split", &[]),
        DockAction::RenderMusicVideo => launch_music_video_picker(),
        DockAction::CoverGenerator => launch_dock_tool("flowork-suno-cover", &[]),
        DockAction::Cleaner => launch_dock_tool("flowork-cleaner", &[]),
        DockAction::PowerMenu => launch_dock_tool("flowork-power-menu", &[]),
        DockAction::ShutdownTimer => launch_power_menu_item("timer"),
        DockAction::Shutdown => launch_power_menu_item("shutdown"),
        DockAction::Restart => launch_power_menu_item("restart"),
        DockAction::Volume => launch_power_menu_item("volume"),
        DockAction::Network => launch_power_menu_item("network"),
    }
}

fn launch_power_menu_item(item: &str) {
    launch_dock_tool("flowork-power-menu", &[OsString::from(item)]);
}

fn launch_dock_tool(tool: &str, arguments: &[OsString]) {
    let mut command = Command::new(FLOWORK_LAUNCHER);
    command.arg(tool).args(arguments);
    if let Err(error) = command.spawn() {
        report_dock_error(&format!("Could not launch {tool}: {error}"));
    }
}

fn launch_audio_transformer(action: &'static str) {
    spawn_dock_worker("flowork-audio-action", move || {
        let selected = match choose_file(
            "Pilih file audio",
            "Audio | *.wav *.mp3 *.flac *.m4a *.aac *.ogg *.opus *.mp4 *.mkv *.webm",
        ) {
            Ok(Some(path)) => path,
            Ok(None) => return,
            Err(error) => {
                report_dock_error(&error);
                return;
            }
        };
        let arguments = [OsString::from(action), selected];
        launch_dock_tool("flowork-transformer", &arguments);
    });
}

fn launch_music_video_picker() {
    spawn_dock_worker("flowork-music-video-picker", || {
        let audio = match choose_file(
            "Pilih musik untuk video",
            "Audio | *.wav *.mp3 *.flac *.m4a *.aac *.ogg *.opus",
        ) {
            Ok(Some(path)) => path,
            Ok(None) => return,
            Err(error) => {
                report_dock_error(&error);
                return;
            }
        };
        let image = match choose_file(
            "Pilih gambar untuk video",
            "Images | *.png *.jpg *.jpeg *.webp *.bmp *.tiff *.tif",
        ) {
            Ok(Some(path)) => path,
            Ok(None) => return,
            Err(error) => {
                report_dock_error(&error);
                return;
            }
        };
        let arguments = [
            OsString::from("--audio"),
            audio,
            OsString::from("--image"),
            image,
        ];
        launch_dock_tool("flowork-render-4k", &arguments);
    });
}

fn spawn_dock_worker(name: &str, worker: impl FnOnce() + Send + 'static) {
    if let Err(error) = thread::Builder::new().name(name.to_owned()).spawn(worker) {
        report_dock_error(&format!("Could not start dock action: {error}"));
    }
}

fn choose_file(title: &str, filter: &str) -> Result<Option<OsString>, String> {
    let output = Command::new("zenity")
        .arg("--file-selection")
        .arg(format!("--title={title}"))
        .arg(format!("--file-filter={filter}"))
        .arg("--file-filter=All files | *")
        .output()
        .map_err(|error| format!("Could not open file picker: {error}"))?;
    if output.status.success() {
        let mut path = output.stdout;
        if path.last() == Some(&b'\n') {
            path.pop();
        }
        if path.is_empty() {
            return Ok(None);
        }
        Ok(Some(OsString::from_vec(path)))
    } else if output.status.code() == Some(1) {
        Ok(None)
    } else {
        Err(format!("File picker exited with status {}.", output.status))
    }
}

fn report_dock_error(message: &str) {
    eprintln!("Flowork desktop dock: {message}");
    if let Err(error) = Command::new("notify-send")
        .args(["Flowork Desktop", message])
        .spawn()
    {
        eprintln!("Could not show dock error notification: {error}");
    }
}

unsafe fn configure_desktop_overlay_input_region(
    widget: *mut c_void,
    screen_w: i32,
    screen_h: i32,
    wallpaper_widget: &wallpaper_widget::WallpaperWidget,
    chrome_profile_widget: &chrome_profile_widget::ChromeProfileWidget,
    focus_timer_widget: &focus_timer_widget::FocusTimerWidget,
    folder_shortcuts_widget: &folder_shortcuts_widget::FolderShortcutsWidget,
    github_trending_widget: &github_trending_widget::GithubTrendingWidget,
    music_widget: &music_widget::MusicWidget,
    system_stats_widget: &system_stats_widget::SystemStatsWidget,
) -> bool {
    let gdk_window = gtk_widget_get_window(widget);
    let display = gdk_display_get_default();
    if gdk_window.is_null() || display.is_null() {
        report_input_region_error(
            "Cannot configure desktop interaction region: desktop window is unavailable.",
        );
        return false;
    }

    let native_wayland = NATIVE_WAYLAND.load(Ordering::SeqCst);
    let mut window_x = 0;
    let mut window_y = 0;
    if !native_wayland && gdk_window_get_origin(gdk_window, &mut window_x, &mut window_y) == 0 {
        report_input_region_error(
            "Cannot configure desktop interaction region: window origin is unavailable.",
        );
        return false;
    }

    let viewport = desktop_scene::viewport_transform(screen_w, screen_h);
    let to_i16 = |value: f64| value.round().clamp(i16::MIN as f64, i16::MAX as f64) as i16;
    let to_u16 = |value: f64| value.ceil().clamp(1.0, u16::MAX as f64) as u16;
    let mut reference_rectangles = tengah_scene::input_rectangles();
    reference_rectangles.push(wallpaper_widget.input_rectangle());
    reference_rectangles.push(chrome_profile_widget.input_rectangle());
    reference_rectangles.push(focus_timer_widget.input_rectangle());
    reference_rectangles.push(folder_shortcuts_widget.input_rectangle());
    reference_rectangles.push(github_trending_widget.input_rectangle());
    reference_rectangles.push(music_widget.input_rectangle());
    reference_rectangles.push(system_stats_widget.input_rectangle());
    let rectangles = reference_rectangles
        .into_iter()
        .map(|(x, y, width, height)| XRectangle {
            x: to_i16(viewport.offset_x + x as f64 * viewport.scale - window_x as f64),
            y: to_i16(viewport.offset_y + y as f64 * viewport.scale - window_y as f64),
            width: to_u16(width as f64 * viewport.scale),
            height: to_u16(height as f64 * viewport.scale),
        })
        .collect::<Vec<_>>();

    if native_wayland {
        let region = cairo_region_create();
        if region.is_null() {
            report_input_region_error(
                "Cannot configure desktop interaction region: Cairo region is unavailable.",
            );
            return false;
        }
        for rectangle in &rectangles {
            let rectangle = cairo_rectangle_int_t {
                x: rectangle.x as c_int,
                y: rectangle.y as c_int,
                width: rectangle.width as c_int,
                height: rectangle.height as c_int,
            };
            if cairo_region_union_rectangle(region, &rectangle) != 0 {
                cairo_region_destroy(region);
                report_input_region_error(
                    "Cannot configure desktop interaction region: Cairo rejected a region.",
                );
                return false;
            }
        }
        gdk_window_input_shape_combine_region(gdk_window, region, 0, 0);
        cairo_region_destroy(region);
        return true;
    }

    if rectangles.len() > c_int::MAX as usize {
        report_input_region_error(
            "Cannot configure desktop interaction region: too many artwork regions.",
        );
        return false;
    }
    let xdisplay = gdk_x11_display_get_xdisplay(display);
    if xdisplay.is_null() {
        report_input_region_error(
            "Cannot configure desktop interaction region: X11 display is unavailable.",
        );
        return false;
    }
    let xid = gdk_x11_window_get_xid(gdk_window);
    XShapeCombineRectangles(
        xdisplay,
        xid,
        SHAPE_INPUT,
        0,
        0,
        rectangles.as_ptr(),
        rectangles.len() as c_int,
        SHAPE_SET,
        UNSORTED,
    );
    XFlush(xdisplay);
    true
}

unsafe extern "C" fn on_refresh(user_data: *mut c_void) -> c_int {
    if GLOBAL_STATE.is_null() {
        return 0;
    }
    let state = &mut *GLOBAL_STATE;
    if state.input_region_initialized {
        return 0;
    }
    if !user_data.is_null() {
        state.input_region_initialized = configure_desktop_overlay_input_region(
            user_data,
            state.screen_w,
            state.screen_h,
            &state.wallpaper_widget,
            &state.chrome_profile_widget,
            &state.focus_timer_widget,
            &state.folder_shortcuts_widget,
            &state.github_trending_widget,
            &state.music_widget,
            &state.system_stats_widget,
        );
    }
    (!state.input_region_initialized) as c_int
}

unsafe extern "C" fn on_digital_clock_refresh(user_data: *mut c_void) -> c_int {
    if !user_data.is_null() {
        gtk_widget_queue_draw(user_data);
    }
    1
}

unsafe extern "C" fn on_wallpaper_refresh(user_data: *mut c_void) -> c_int {
    if GLOBAL_STATE.is_null() {
        return 0;
    }
    let state = &mut *GLOBAL_STATE;
    let (changed, error) = state.wallpaper_widget.refresh();
    if let Some(error) = error {
        report_dock_error(&format!("Wallpaper widget: {error}"));
    }
    if changed && !user_data.is_null() {
        gtk_widget_queue_draw(user_data);
    }
    1
}

unsafe extern "C" fn on_music_refresh(user_data: *mut c_void) -> c_int {
    if GLOBAL_STATE.is_null() {
        return 0;
    }
    let state = &mut *GLOBAL_STATE;
    let (changed, error) = state.music_widget.refresh();
    if let Some(error) = error {
        report_dock_error(&format!("Music player widget: {error}"));
    }
    if changed && !user_data.is_null() {
        gtk_widget_queue_draw(user_data);
    }
    1
}

unsafe extern "C" fn on_github_trending_refresh(user_data: *mut c_void) -> c_int {
    if GLOBAL_STATE.is_null() {
        return 0;
    }
    let state = &mut *GLOBAL_STATE;
    let (changed, error) = state.github_trending_widget.refresh();
    if let Some(error) = error {
        report_dock_error(&format!("GitHub Trending widget: {error}"));
    }
    if changed && !user_data.is_null() {
        gtk_widget_queue_draw(user_data);
    }
    1
}

unsafe extern "C" fn on_crypto_prices_refresh(user_data: *mut c_void) -> c_int {
    if GLOBAL_STATE.is_null() {
        return 0;
    }
    let state = &mut *GLOBAL_STATE;
    let (changed, error) = state.crypto_prices_widget.refresh();
    if let Some(error) = error {
        report_dock_error(&format!("Crypto prices widget: {error}"));
    }
    if changed && !user_data.is_null() {
        gtk_widget_queue_draw(user_data);
    }
    1
}

unsafe fn queue_widget_draw_area(widget: *mut c_void, bounds: (f64, f64, f64, f64)) {
    let mut window_x = 0;
    let mut window_y = 0;
    gtk_window_get_position(widget, &mut window_x, &mut window_y);
    let (left, top, right, bottom) = bounds;
    let left = left.floor();
    let top = top.floor();
    gtk_widget_queue_draw_area(
        widget,
        left as i32 - window_x,
        top as i32 - window_y,
        (right.ceil() - left).max(1.0) as i32,
        (bottom.ceil() - top).max(1.0) as i32,
    );
}

unsafe extern "C" fn on_network_refresh(user_data: *mut c_void) -> c_int {
    if GLOBAL_STATE.is_null() {
        return 0;
    }
    let state = &mut *GLOBAL_STATE;
    let (changed, error) = state.network_widget.refresh();
    if let Some(error) = error {
        report_dock_error(&format!("Network widget: {error}"));
    }
    if changed && !user_data.is_null() {
        queue_widget_draw_area(
            user_data,
            state
                .network_widget
                .screen_bounds(state.screen_w, state.screen_h),
        );
    }
    1
}

unsafe extern "C" fn on_focus_timer_refresh(user_data: *mut c_void) -> c_int {
    if GLOBAL_STATE.is_null() {
        return 0;
    }
    let state = &mut *GLOBAL_STATE;
    if state.focus_timer_widget.refresh() && !user_data.is_null() {
        queue_widget_draw_area(
            user_data,
            state
                .focus_timer_widget
                .screen_bounds(state.screen_w, state.screen_h),
        );
    }
    1
}

unsafe extern "C" fn on_weather_refresh(user_data: *mut c_void) -> c_int {
    if GLOBAL_STATE.is_null() {
        return 0;
    }
    let state = &mut *GLOBAL_STATE;
    let (changed, error) = state.weather_widget.refresh();
    if let Some(error) = error {
        report_dock_error(&format!("Weather widget: {error}"));
    }
    if changed && !user_data.is_null() {
        queue_widget_draw_area(
            user_data,
            state
                .weather_widget
                .screen_bounds(state.screen_w, state.screen_h),
        );
    }
    1
}

unsafe extern "C" fn on_storage_refresh(user_data: *mut c_void) -> c_int {
    if GLOBAL_STATE.is_null() {
        return 0;
    }
    let state = &mut *GLOBAL_STATE;
    let (changed, error) = state.storage_widget.refresh();
    if let Some(error) = error {
        report_dock_error(&format!("Storage widget: {error}"));
    }
    if changed && !user_data.is_null() {
        queue_widget_draw_area(
            user_data,
            state
                .storage_widget
                .screen_bounds(state.screen_w, state.screen_h),
        );
    }
    1
}

unsafe extern "C" fn on_music_animation_tick(user_data: *mut c_void) -> c_int {
    if GLOBAL_STATE.is_null() {
        return 0;
    }
    let state = &mut *GLOBAL_STATE;
    if state.music_widget.animation_tick() && !user_data.is_null() {
        gtk_widget_queue_draw(user_data);
    }
    1
}

unsafe extern "C" fn on_system_stats_refresh(user_data: *mut c_void) -> c_int {
    if GLOBAL_STATE.is_null() {
        return 0;
    }
    let state = &mut *GLOBAL_STATE;
    let (changed, error) = state.system_stats_widget.refresh();
    if let Some(error) = error {
        report_dock_error(&format!("System stats widget: {error}"));
    }
    if changed && !user_data.is_null() {
        gtk_widget_queue_draw(user_data);
    }
    1
}

unsafe extern "C" fn on_top_process_refresh(user_data: *mut c_void) -> c_int {
    if GLOBAL_STATE.is_null() {
        return 0;
    }
    let state = &mut *GLOBAL_STATE;
    let (changed, error) = state.top_process_widget.refresh();
    if let Some(error) = error {
        report_dock_error(&format!("Top process widget: {error}"));
    }
    if changed && !user_data.is_null() {
        gtk_widget_queue_draw(user_data);
    }
    1
}

unsafe fn configure_wayland_layer_shell(window: *mut c_void) -> Result<(), String> {
    const LAYER_BOTTOM: c_int = 1;
    const EDGE_LEFT: c_int = 0;
    const EDGE_RIGHT: c_int = 1;
    const EDGE_TOP: c_int = 2;
    const EDGE_BOTTOM: c_int = 3;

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
    type SetKeyboardInteractivity = unsafe extern "C" fn(*mut c_void, c_int);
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
    let set_keyboard_interactivity: SetKeyboardInteractivity = layer_shell_symbol!(
        "gtk_layer_set_keyboard_interactivity",
        SetKeyboardInteractivity
    );
    let set_exclusive_zone: SetExclusiveZone =
        layer_shell_symbol!("gtk_layer_set_exclusive_zone", SetExclusiveZone);
    let set_namespace: SetNamespace = layer_shell_symbol!("gtk_layer_set_namespace", SetNamespace);

    init_for_window(window);
    set_layer(window, LAYER_BOTTOM);
    for edge in [EDGE_LEFT, EDGE_RIGHT, EDGE_TOP, EDGE_BOTTOM] {
        set_anchor(window, edge, 1);
    }
    set_keyboard_interactivity(window, 0);
    set_exclusive_zone(window, 0);
    let namespace = CString::new("flowork-desktop").expect("layer namespace is valid");
    set_namespace(window, namespace.as_ptr());
    Ok(())
}

fn main() {
    println!("Flowork Niri desktop layer (Rust)");

    unsafe {
        gtk_init(ptr::null_mut(), ptr::null_mut());
        let display = gdk_display_get_default();
        if display.is_null() {
            eprintln!("Unable to acquire the GDK display.");
            return;
        }
        let display_name = gdk_display_get_name(display);
        if display_name.is_null() {
            eprintln!("GDK display name is unavailable.");
            return;
        }
        let native_wayland = CStr::from_ptr(display_name)
            .to_bytes()
            .starts_with(b"wayland");
        NATIVE_WAYLAND.store(native_wayland, Ordering::SeqCst);

        let screen = gdk_screen_get_default();
        if screen.is_null() {
            eprintln!("Unable to acquire the default GDK screen.");
            return;
        }
        let screen_w = gdk_screen_get_width(screen);
        let screen_h = gdk_screen_get_height(screen);
        let music_widget = match music_widget::MusicWidget::new() {
            Ok(widget) => widget,
            Err(error) => {
                report_dock_error(&format!(
                    "Could not initialize the music player widget; using defaults: {error}"
                ));
                music_widget::MusicWidget::default()
            }
        };
        let system_stats_widget = match system_stats_widget::SystemStatsWidget::new() {
            Ok(widget) => widget,
            Err(error) => {
                report_dock_error(&format!(
                    "Could not load system stats widget settings; using defaults: {error}"
                ));
                match system_stats_widget::SystemStatsWidget::with_defaults() {
                    Ok(widget) => widget,
                    Err(error) => {
                        report_dock_error(&format!(
                            "Could not start GPU telemetry; CPU and RAM statistics remain available: {error}"
                        ));
                        system_stats_widget::SystemStatsWidget::fallback()
                    }
                }
            }
        };
        let top_process_widget = match top_process_widget::TopProcessWidget::new() {
            Ok(widget) => widget,
            Err(error) => {
                report_dock_error(&format!(
                    "Could not load top process widget settings; using defaults: {error}"
                ));
                top_process_widget::TopProcessWidget::fallback()
            }
        };
        let digital_clock_widget = match digital_clock_widget::DigitalClockWidget::new() {
            Ok(widget) => widget,
            Err(error) => {
                report_dock_error(&format!(
                    "Could not load digital clock settings; using defaults: {error}"
                ));
                digital_clock_widget::DigitalClockWidget::fallback()
            }
        };
        let wallpaper_widget = match wallpaper_widget::WallpaperWidget::new() {
            Ok(widget) => widget,
            Err(error) => {
                report_dock_error(&format!(
                    "Could not start wallpaper widget; using defaults: {error}"
                ));
                wallpaper_widget::WallpaperWidget::fallback()
            }
        };
        let mut chrome_profile_widget = match chrome_profile_widget::ChromeProfileWidget::new() {
            Ok(widget) => widget,
            Err(error) => {
                report_dock_error(&format!(
                    "Could not load Chrome profile widget; using defaults: {error}"
                ));
                chrome_profile_widget::ChromeProfileWidget::fallback()
            }
        };
        let app_grid_widget = match app_grid_widget::AppGridWidget::new(&mut chrome_profile_widget)
        {
            Ok(widget) => widget,
            Err(error) => {
                report_dock_error(&format!(
                    "Could not load application grid settings; using defaults: {error}"
                ));
                app_grid_widget::AppGridWidget::fallback(&mut chrome_profile_widget)
            }
        };
        let crypto_prices_widget = match crypto_prices_widget::CryptoPricesWidget::new() {
            Ok(widget) => widget,
            Err(error) => {
                report_dock_error(&format!(
                    "Could not start crypto prices widget updater; using defaults: {error}"
                ));
                crypto_prices_widget::CryptoPricesWidget::fallback()
            }
        };
        let network_widget = match network_widget::NetworkWidget::new() {
            Ok(widget) => widget,
            Err(error) => {
                report_dock_error(&format!(
                    "Could not load network widget settings; using defaults: {error}"
                ));
                network_widget::NetworkWidget::fallback()
            }
        };
        let focus_timer_widget = match focus_timer_widget::FocusTimerWidget::new() {
            Ok(widget) => widget,
            Err(error) => {
                report_dock_error(&format!(
                    "Could not load focus timer settings; using defaults: {error}"
                ));
                focus_timer_widget::FocusTimerWidget::fallback()
            }
        };
        let weather_widget = match weather_widget::WeatherWidget::new() {
            Ok(widget) => widget,
            Err(error) => {
                report_dock_error(&format!(
                    "Could not start weather widget; using defaults: {error}"
                ));
                weather_widget::WeatherWidget::fallback()
            }
        };
        let storage_widget = match storage_widget::StorageWidget::new() {
            Ok(widget) => widget,
            Err(error) => {
                report_dock_error(&format!(
                    "Could not load storage widget settings; using defaults: {error}"
                ));
                storage_widget::StorageWidget::fallback()
            }
        };
        let folder_shortcuts_widget = match folder_shortcuts_widget::FolderShortcutsWidget::new() {
            Ok(widget) => widget,
            Err(error) => {
                report_dock_error(&format!(
                    "Could not load folder shortcuts settings; using defaults: {error}"
                ));
                folder_shortcuts_widget::FolderShortcutsWidget::fallback()
            }
        };
        let github_trending_widget = match github_trending_widget::GithubTrendingWidget::new() {
            Ok(widget) => widget,
            Err(error) => {
                report_dock_error(&format!(
                    "Could not start GitHub Trending widget updater: {error}"
                ));
                github_trending_widget::GithubTrendingWidget::fallback()
            }
        };
        let state = Box::new(DesktopState {
            screen_w,
            screen_h,
            hovered_tengah_layer: None,
            crypto_prices_widget,
            network_widget,
            focus_timer_widget,
            weather_widget,
            storage_widget,
            digital_clock_widget,
            folder_shortcuts_widget,
            app_grid_widget,
            github_trending_widget,
            music_widget,
            system_stats_widget,
            top_process_widget,
            wallpaper_widget,
            chrome_profile_widget,
            input_region_initialized: false,
        });
        GLOBAL_STATE = Box::into_raw(state);

        let window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        if native_wayland {
            if let Err(error) = configure_wayland_layer_shell(window) {
                eprintln!("Unable to place desktop layer on Niri: {error}");
                return;
            }
        }
        let title = CString::new("Flowork Niri Desktop").expect("window title is valid");
        gtk_window_set_title(window, title.as_ptr());
        gtk_window_set_default_size(window, screen_w, screen_h);
        gtk_window_set_decorated(window, 0);
        gtk_widget_set_app_paintable(window, 1);
        gtk_window_set_skip_taskbar_hint(window, 1);
        gtk_window_set_skip_pager_hint(window, 1);
        gtk_window_set_accept_focus(window, 0);
        if !native_wayland {
            gtk_window_set_keep_below(window, 1);
            gtk_window_set_type_hint(window, GDK_WINDOW_TYPE_HINT_DESKTOP);
            gtk_window_stick(window);
        }

        let visual = gdk_screen_get_rgba_visual(screen);
        if !visual.is_null() {
            gtk_widget_set_visual(window, visual);
        }

        let draw_signal = CString::new("draw").expect("signal name is valid");
        g_signal_connect_data(
            window,
            draw_signal.as_ptr(),
            Some(std::mem::transmute::<*const (), unsafe extern "C" fn()>(
                on_draw as *const (),
            )),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        );
        gtk_widget_add_events(
            window,
            GDK_POINTER_MOTION_MASK
                | GDK_BUTTON1_MOTION_MASK
                | GDK_LEAVE_NOTIFY_MASK
                | GDK_BUTTON_PRESS_MASK
                | GDK_BUTTON_RELEASE_MASK,
        );
        let motion_signal = CString::new("motion-notify-event").expect("signal name is valid");
        g_signal_connect_data(
            window,
            motion_signal.as_ptr(),
            Some(std::mem::transmute::<*const (), unsafe extern "C" fn()>(
                on_pointer_motion as *const (),
            )),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        );
        let leave_signal = CString::new("leave-notify-event").expect("signal name is valid");
        g_signal_connect_data(
            window,
            leave_signal.as_ptr(),
            Some(std::mem::transmute::<*const (), unsafe extern "C" fn()>(
                on_pointer_leave as *const (),
            )),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        );
        let button_signal = CString::new("button-press-event").expect("signal name is valid");
        g_signal_connect_data(
            window,
            button_signal.as_ptr(),
            Some(std::mem::transmute::<*const (), unsafe extern "C" fn()>(
                on_pointer_button_press as *const (),
            )),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        );
        let button_release_signal =
            CString::new("button-release-event").expect("signal name is valid");
        g_signal_connect_data(
            window,
            button_release_signal.as_ptr(),
            Some(std::mem::transmute::<*const (), unsafe extern "C" fn()>(
                on_pointer_button_release as *const (),
            )),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        );

        gtk_widget_show_all(window);
        if let Some(state) = GLOBAL_STATE.as_mut() {
            state.input_region_initialized = configure_desktop_overlay_input_region(
                window,
                screen_w,
                screen_h,
                &state.wallpaper_widget,
                &state.chrome_profile_widget,
                &state.focus_timer_widget,
                &state.folder_shortcuts_widget,
                &state.github_trending_widget,
                &state.music_widget,
                &state.system_stats_widget,
            );
        }

        g_timeout_add(1000, Some(on_refresh), window);
        g_timeout_add(1000, Some(on_digital_clock_refresh), window);
        g_timeout_add(2000, Some(on_wallpaper_refresh), window);
        g_timeout_add(1000, Some(on_crypto_prices_refresh), window);
        g_timeout_add(1000, Some(on_network_refresh), window);
        g_timeout_add(1000, Some(on_focus_timer_refresh), window);
        g_timeout_add(5000, Some(on_weather_refresh), window);
        g_timeout_add(5000, Some(on_storage_refresh), window);
        g_timeout_add(500, Some(on_music_refresh), window);
        g_timeout_add(30_000, Some(on_github_trending_refresh), window);
        g_timeout_add(100, Some(on_music_animation_tick), window);
        g_timeout_add(500, Some(on_system_stats_refresh), window);
        g_timeout_add(1000, Some(on_top_process_refresh), window);
        gtk_main();
    }
}

#[cfg(test)]
mod tests {
    use super::{dock_action_for_layer, DockAction};

    #[test]
    fn dock_action_mapping_matches_the_nine_icons() {
        assert_eq!(dock_action_for_layer(9), Some(DockAction::Screenshot));
        assert_eq!(dock_action_for_layer(10), Some(DockAction::SplitVocals));
        assert_eq!(
            dock_action_for_layer(11),
            Some(DockAction::SpeedTo59Seconds)
        );
        assert_eq!(
            dock_action_for_layer(12),
            Some(DockAction::VocalBassMastering)
        );
        assert_eq!(dock_action_for_layer(13), Some(DockAction::SplitPlaylist));
        assert_eq!(
            dock_action_for_layer(14),
            Some(DockAction::RenderMusicVideo)
        );
        assert_eq!(dock_action_for_layer(15), Some(DockAction::CoverGenerator));
        assert_eq!(dock_action_for_layer(16), Some(DockAction::Cleaner));
        assert_eq!(dock_action_for_layer(18), Some(DockAction::PowerMenu));
        assert_eq!(dock_action_for_layer(19), Some(DockAction::ShutdownTimer));
        assert_eq!(dock_action_for_layer(20), Some(DockAction::Shutdown));
        assert_eq!(dock_action_for_layer(21), Some(DockAction::Restart));
        assert_eq!(dock_action_for_layer(22), Some(DockAction::Volume));
        assert_eq!(dock_action_for_layer(23), Some(DockAction::Network));
        assert_eq!(dock_action_for_layer(8), None);
        assert_eq!(dock_action_for_layer(17), None);
    }
}
