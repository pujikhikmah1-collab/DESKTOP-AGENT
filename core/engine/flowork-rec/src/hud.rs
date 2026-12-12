use crate::ffmpeg::stop_recording;
use crate::gtk_sys::*;
use crate::state::RecordingState;
use std::ffi::{c_void, CString};
use std::path::PathBuf;
use std::process::Command;
use std::ptr;
use std::time::{SystemTime, UNIX_EPOCH};

static mut FFMPEG_PID: u32 = 0;
static mut TIMER_LABEL: *mut c_void = ptr::null_mut();
static mut START_TIME_SECS: u64 = 0;
static mut RECORD_RES: Option<String> = None;
static mut OUTPUT_FILE: Option<PathBuf> = None;
static mut HUD_WINDOW: *mut c_void = ptr::null_mut();

unsafe extern "C" fn on_stop_clicked(_btn: *mut c_void, _data: *mut c_void) {
    do_stop_and_exit();
}

fn do_stop_and_exit() {
    unsafe {
        if !HUD_WINDOW.is_null() {
            gtk_widget_destroy(HUD_WINDOW);
            HUD_WINDOW = ptr::null_mut();
        }
    }

    let pid = unsafe { FFMPEG_PID };
    if pid > 0 {
        let _ = stop_recording(pid);
    }
    RecordingState::clear();

    let out_path = unsafe { OUTPUT_FILE.clone() };
    let res = unsafe { RECORD_RES.clone() };

    if let (Some(path), Some(res_str)) = (out_path, res) {
        let current_exe = std::env::current_exe().unwrap_or_else(|_| "flowork-rec".into());
        let _ = Command::new(current_exe)
            .args([
                "--done",
                "--file",
                &path.to_string_lossy(),
                "--resolution",
                &res_str,
            ])
            .spawn();
    }

    unsafe {
        gtk_main_quit();
    }
}

unsafe extern "C" fn on_timer_tick(_data: *mut c_void) -> i32 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let elapsed = if now >= START_TIME_SECS {
        now - START_TIME_SECS
    } else {
        0
    };

    let hours = elapsed / 3600;
    let minutes = (elapsed % 3600) / 60;
    let seconds = elapsed % 60;

    let time_str = if hours > 0 {
        format!("{:02}:{:02}:{:02}", hours, minutes, seconds)
    } else {
        format!("{:02}:{:02}", minutes, seconds)
    };

    if !TIMER_LABEL.is_null() {
        let markup = CString::new(format!(
            "<span font_desc='JetBrains Mono, monospace 13' weight='heavy' foreground='#ffffff'>{}</span>",
            time_str
        ))
        .unwrap();
        gtk_label_set_markup(TIMER_LABEL, markup.as_ptr());
    }

    // Check if FFmpeg is still alive
    if FFMPEG_PID > 0 && libc::kill(FFMPEG_PID as i32, 0) != 0 {
        do_stop_and_exit();
        return 0; // stop timer
    }

    1 // keep timer running
}

pub fn run_hud(ffmpeg_pid: u32, res: String, fps: u32, out_file: PathBuf) {
    unsafe {
        gtk_init(ptr::null_mut(), ptr::null_mut());

        FFMPEG_PID = ffmpeg_pid;
        RECORD_RES = Some(res.clone());
        OUTPUT_FILE = Some(out_file);
        START_TIME_SECS = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        let css = CString::new(
            r#"
            * {
                all: unset;
                font-family: 'JetBrains Mono', 'Inter', -apple-system, sans-serif;
            }
            window {
                background-color: transparent;
            }
            #hud_pill {
                background-color: #080d17;
                border: 1.5px solid rgba(0, 242, 254, 0.5);
                border-radius: 9999px;
                padding: 6px 14px;
                box-shadow: 0 8px 32px rgba(0, 0, 0, 0.9), 0 0 16px rgba(0, 242, 254, 0.25);
            }
            #rec_pill {
                background-color: rgba(255, 59, 48, 0.18);
                border: 1px solid rgba(255, 59, 48, 0.6);
                border-radius: 9999px;
                padding: 3px 10px;
            }
            #badge_pill {
                background-color: rgba(0, 242, 254, 0.08);
                border: 1px solid rgba(0, 242, 254, 0.35);
                border-radius: 9999px;
                padding: 3px 10px;
            }
            button#btn_hud_stop {
                background-image: linear-gradient(135deg, #ff3b30 0%, #c41c2c 100%);
                border: 1px solid rgba(255, 255, 255, 0.3);
                border-radius: 9999px;
                color: #ffffff;
                font-family: 'JetBrains Mono', monospace;
                font-size: 11px;
                font-weight: 800;
                padding: 6px 18px;
                box-shadow: 0 2px 12px rgba(255, 59, 48, 0.6);
                margin-left: 6px;
            }
            button#btn_hud_stop:hover {
                background-image: linear-gradient(135deg, #ff5347 0%, #e02435 100%);
                box-shadow: 0 4px 20px rgba(255, 59, 48, 0.9);
            }
            button#btn_hud_stop:active {
                background-image: linear-gradient(135deg, #c41c2c 0%, #990014 100%);
            }
            "#,
        )
        .unwrap();

        let css_prov = gtk_css_provider_new();
        gtk_css_provider_load_from_data(css_prov, css.as_ptr() as *const u8, -1, ptr::null_mut());
        let screen = gdk_screen_get_default();
        gtk_style_context_add_provider_for_screen(screen, css_prov, 800);

        let win = gtk_window_new(0); // GTK_WINDOW_TOPLEVEL
        HUD_WINDOW = win;
        let title = CString::new("Flowork Rec HUD").unwrap();
        gtk_window_set_title(win, title.as_ptr());
        gtk_window_set_decorated(win, 0); // borderless
        gtk_window_set_keep_above(win, 1);
        gtk_window_set_skip_taskbar_hint(win, 1);

        // RGBA visual for smooth rounded transparency
        let visual = gdk_screen_get_rgba_visual(screen);
        if !visual.is_null() {
            gtk_widget_set_visual(win, visual);
        }

        // Dynamic positioning at top-right below panel
        let screen_w = gdk_screen_get_width(screen);
        let hud_w = 360;
        let hud_x = if screen_w > 400 {
            screen_w - hud_w - 24
        } else {
            10
        };
        let hud_y = 36;
        gtk_window_move(win, hud_x, hud_y);

        let hud_pill = gtk_box_new(0, 10); // HORIZONTAL, spacing 10
        let hud_pill_name = CString::new("hud_pill").unwrap();
        gtk_widget_set_name(hud_pill, hud_pill_name.as_ptr());

        // 1. Rec indicator pill
        let rec_box = gtk_box_new(0, 0);
        let rec_box_name = CString::new("rec_pill").unwrap();
        gtk_widget_set_name(rec_box, rec_box_name.as_ptr());
        let rec_dot = gtk_label_new(ptr::null());
        let rec_dot_text = CString::new(
            "<span foreground='#ff3b30' font_desc='monospace 9' weight='heavy'>● REC</span>",
        )
        .unwrap();
        gtk_label_set_markup(rec_dot, rec_dot_text.as_ptr());
        gtk_box_pack_start(rec_box, rec_dot, 0, 0, 0);
        gtk_box_pack_start(hud_pill, rec_box, 0, 0, 0);

        // 2. Timer Label
        let timer_lbl = gtk_label_new(ptr::null());
        let timer_text = CString::new(
            "<span font_desc='JetBrains Mono, monospace 13' weight='heavy' foreground='#ffffff'>00:00</span>",
        )
        .unwrap();
        gtk_label_set_markup(timer_lbl, timer_text.as_ptr());
        TIMER_LABEL = timer_lbl;
        gtk_box_pack_start(hud_pill, timer_lbl, 0, 0, 4);

        // 3. Quality & FPS Badge Pill
        let badge_box = gtk_box_new(0, 0);
        let badge_box_name = CString::new("badge_pill").unwrap();
        gtk_widget_set_name(badge_box, badge_box_name.as_ptr());
        let badge_lbl = gtk_label_new(ptr::null());
        let badge_text = CString::new(format!(
            "<span font_desc='JetBrains Mono, monospace 9' weight='bold' foreground='#00f2fe'>{} • {}FPS</span>",
            res.to_uppercase(),
            fps
        ))
        .unwrap();
        gtk_label_set_markup(badge_lbl, badge_text.as_ptr());
        gtk_box_pack_start(badge_box, badge_lbl, 0, 0, 0);
        gtk_box_pack_start(hud_pill, badge_box, 0, 0, 0);

        // 4. Stop Recording Button
        let stop_text = CString::new("■ STOP").unwrap();
        let stop_btn = gtk_button_new_with_label(stop_text.as_ptr());
        let stop_name = CString::new("btn_hud_stop").unwrap();
        gtk_widget_set_name(stop_btn, stop_name.as_ptr());
        let click_sig = CString::new("clicked").unwrap();
        g_signal_connect_data(
            stop_btn,
            click_sig.as_ptr(),
            Some(on_stop_clicked),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_start(hud_pill, stop_btn, 0, 0, 0);

        gtk_container_add(win, hud_pill);

        // 1-second interval timer
        g_timeout_add(1000, Some(on_timer_tick), ptr::null_mut());

        gtk_widget_show_all(win);
        gtk_main();
    }
}
