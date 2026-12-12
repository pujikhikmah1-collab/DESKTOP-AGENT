use crate::ffmpeg::get_file_size_formatted;
use crate::gtk_sys::*;
use std::ffi::{c_void, CString};
use std::path::PathBuf;
use std::process::Command;
use std::ptr;

static mut DONE_WINDOW: *mut c_void = ptr::null_mut();
static mut TARGET_FILE: Option<PathBuf> = None;

unsafe extern "C" fn on_play_clicked(_btn: *mut c_void, _data: *mut c_void) {
    if let Some(path) = &TARGET_FILE {
        let _ = Command::new("xdg-open").arg(path).spawn();
    }
}

unsafe extern "C" fn on_open_folder_clicked(_btn: *mut c_void, _data: *mut c_void) {
    if let Some(path) = &TARGET_FILE {
        if let Some(parent) = path.parent() {
            let _ = Command::new("xdg-open").arg(parent).spawn();
        }
    }
}

unsafe extern "C" fn on_copy_path_clicked(_btn: *mut c_void, _data: *mut c_void) {
    if let Some(path) = &TARGET_FILE {
        let p_str = path.to_string_lossy();
        let _ = Command::new("sh")
            .arg("-c")
            .arg(format!("printf '%s' '{}' | xclip -selection clipboard", p_str))
            .spawn();
    }
}

unsafe extern "C" fn on_close_clicked(_btn: *mut c_void, _data: *mut c_void) {
    if !DONE_WINDOW.is_null() {
        gtk_widget_destroy(DONE_WINDOW);
        DONE_WINDOW = ptr::null_mut();
    }
    gtk_main_quit();
}

pub fn show_done_dialog(file_path: &str, res: &str) {
    unsafe {
        gtk_init(ptr::null_mut(), ptr::null_mut());

        let pbuf = PathBuf::from(file_path);
        TARGET_FILE = Some(pbuf.clone());
        let filename = pbuf
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();

        let size_str = get_file_size_formatted(&pbuf);

        let css = CString::new(
            r#"
            * {
                all: unset;
                font-family: 'JetBrains Mono', 'Inter', -apple-system, sans-serif;
            }
            window {
                background-color: transparent;
            }
            #done_root {
                background-color: #0b111e;
                border: 1.5px solid rgba(56, 239, 125, 0.45);
                border-radius: 18px;
                padding: 18px 22px;
                box-shadow: 0 16px 48px rgba(0, 0, 0, 0.95), 0 0 24px rgba(56, 239, 125, 0.2);
            }
            #meta_box {
                background-color: rgba(255, 255, 255, 0.03);
                border: 1px solid rgba(255, 255, 255, 0.08);
                border-radius: 12px;
                padding: 12px 16px;
            }
            button#btn_play {
                background-image: linear-gradient(135deg, #11998e 0%, #38ef7d 100%);
                border: none;
                border-radius: 10px;
                color: #040914;
                font-size: 11px;
                font-weight: 800;
                padding: 8px 18px;
                box-shadow: 0 4px 16px rgba(56, 239, 125, 0.4);
            }
            button#btn_play:hover {
                background-image: linear-gradient(135deg, #38ef7d 0%, #11998e 100%);
                box-shadow: 0 4px 22px rgba(56, 239, 125, 0.7);
            }
            button#btn_sec {
                background-color: rgba(255, 255, 255, 0.06);
                border: 1px solid rgba(255, 255, 255, 0.16);
                border-radius: 10px;
                color: #cbd5e1;
                font-size: 11px;
                font-weight: 700;
                padding: 8px 14px;
            }
            button#btn_sec:hover {
                background-color: rgba(255, 255, 255, 0.12);
                border-color: rgba(0, 242, 254, 0.45);
                color: #ffffff;
            }
            button#btn_close_done {
                background-color: rgba(255, 255, 255, 0.08);
                border: 1px solid rgba(255, 255, 255, 0.16);
                border-radius: 9999px;
                color: #94a3b8;
                font-size: 11px;
                font-weight: bold;
                padding: 4px 10px;
            }
            button#btn_close_done:hover {
                background-color: #ff3b30;
                border-color: #ff3b30;
                color: #ffffff;
            }
            "#,
        )
        .unwrap();

        let css_prov = gtk_css_provider_new();
        gtk_css_provider_load_from_data(css_prov, css.as_ptr() as *const u8, -1, ptr::null_mut());
        let screen = gdk_screen_get_default();
        gtk_style_context_add_provider_for_screen(screen, css_prov, 800);

        let win = gtk_window_new(0); // GTK_WINDOW_TOPLEVEL
        DONE_WINDOW = win;
        let title = CString::new("Recording Completed").unwrap();
        gtk_window_set_title(win, title.as_ptr());
        gtk_window_set_decorated(win, 0); // Frameless
        gtk_window_set_keep_above(win, 1);
        gtk_window_set_position(win, 1); // CENTER
        gtk_window_set_default_size(win, 520, 240);

        let visual = gdk_screen_get_rgba_visual(screen);
        if !visual.is_null() {
            gtk_widget_set_visual(win, visual);
        }

        let done_root = gtk_box_new(1, 10);
        let done_root_name = CString::new("done_root").unwrap();
        gtk_widget_set_name(done_root, done_root_name.as_ptr());
        gtk_container_add(win, done_root);

        // Header Row
        let header_row = gtk_box_new(0, 10);
        let title_col = gtk_box_new(1, 2);

        let title_lbl = gtk_label_new(ptr::null());
        let title_markup = CString::new(
            "<span font_desc='JetBrains Mono 12' weight='heavy' foreground='#38ef7d'>REKAMAN SELESAI DISIMPAN</span>",
        )
        .unwrap();
        gtk_label_set_markup(title_lbl, title_markup.as_ptr());
        gtk_label_set_xalign(title_lbl, 0.0);
        gtk_box_pack_start(title_col, title_lbl, 0, 0, 0);

        let sub_lbl = gtk_label_new(ptr::null());
        let sub_markup = CString::new(
            "<span font_desc='Inter 9' foreground='#94a3b8'>Video High-Definition tersimpan di direktori Videos</span>",
        )
        .unwrap();
        gtk_label_set_markup(sub_lbl, sub_markup.as_ptr());
        gtk_label_set_xalign(sub_lbl, 0.0);
        gtk_box_pack_start(title_col, sub_lbl, 0, 0, 0);

        gtk_box_pack_start(header_row, title_col, 1, 1, 0);

        // Top right close button
        let close_lbl = CString::new("✕").unwrap();
        let close_btn = gtk_button_new_with_label(close_lbl.as_ptr());
        let close_btn_name = CString::new("btn_close_done").unwrap();
        gtk_widget_set_name(close_btn, close_btn_name.as_ptr());
        let sig_clicked = CString::new("clicked").unwrap();
        g_signal_connect_data(
            close_btn,
            sig_clicked.as_ptr(),
            Some(on_close_clicked),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_start(header_row, close_btn, 0, 0, 0);

        gtk_box_pack_start(done_root, header_row, 0, 0, 2);

        // Metadata Box
        let meta_box = gtk_box_new(1, 6);
        let meta_box_name = CString::new("meta_box").unwrap();
        gtk_widget_set_name(meta_box, meta_box_name.as_ptr());

        // Filename
        let fn_lbl = gtk_label_new(ptr::null());
        let fn_markup = CString::new(format!(
            "<span font_desc='JetBrains Mono 10' weight='bold' foreground='#00f2fe'>{}</span>",
            filename
        ))
        .unwrap();
        gtk_label_set_markup(fn_lbl, fn_markup.as_ptr());
        gtk_label_set_xalign(fn_lbl, 0.0);
        gtk_box_pack_start(meta_box, fn_lbl, 0, 0, 2);

        // Stats Row
        let stats_row = gtk_box_new(0, 16);
        let res_lbl = gtk_label_new(ptr::null());
        let res_markup = CString::new(format!(
            "<span font_desc='JetBrains Mono 9' foreground='#64748b'>Resolusi: </span><span font_desc='JetBrains Mono 9' weight='bold' foreground='#ffffff'>{}</span>",
            res.to_uppercase()
        ))
        .unwrap();
        gtk_label_set_markup(res_lbl, res_markup.as_ptr());
        gtk_box_pack_start(stats_row, res_lbl, 0, 0, 0);

        let size_lbl = gtk_label_new(ptr::null());
        let size_markup = CString::new(format!(
            "<span font_desc='JetBrains Mono 9' foreground='#64748b'>Ukuran: </span><span font_desc='JetBrains Mono 9' weight='bold' foreground='#ffffff'>{}</span>",
            size_str
        ))
        .unwrap();
        gtk_label_set_markup(size_lbl, size_markup.as_ptr());
        gtk_box_pack_start(stats_row, size_lbl, 0, 0, 0);

        gtk_box_pack_start(meta_box, stats_row, 0, 0, 2);
        gtk_box_pack_start(done_root, meta_box, 0, 0, 6);

        // Action Buttons Row
        let act_box = gtk_box_new(0, 8);

        let btn_play_text = CString::new("PUTAR VIDEO").unwrap();
        let btn_play = gtk_button_new_with_label(btn_play_text.as_ptr());
        let btn_play_name = CString::new("btn_play").unwrap();
        gtk_widget_set_name(btn_play, btn_play_name.as_ptr());
        g_signal_connect_data(
            btn_play,
            sig_clicked.as_ptr(),
            Some(on_play_clicked),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_start(act_box, btn_play, 0, 0, 0);

        let btn_fold_text = CString::new("BUKA FOLDER").unwrap();
        let btn_fold = gtk_button_new_with_label(btn_fold_text.as_ptr());
        let btn_sec_name = CString::new("btn_sec").unwrap();
        gtk_widget_set_name(btn_fold, btn_sec_name.as_ptr());
        g_signal_connect_data(
            btn_fold,
            sig_clicked.as_ptr(),
            Some(on_open_folder_clicked),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_start(act_box, btn_fold, 0, 0, 0);

        let btn_copy_text = CString::new("SALIN PATH").unwrap();
        let btn_copy = gtk_button_new_with_label(btn_copy_text.as_ptr());
        gtk_widget_set_name(btn_copy, btn_sec_name.as_ptr());
        g_signal_connect_data(
            btn_copy,
            sig_clicked.as_ptr(),
            Some(on_copy_path_clicked),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_start(act_box, btn_copy, 0, 0, 0);

        let btn_close_text = CString::new("TUTUP").unwrap();
        let btn_close = gtk_button_new_with_label(btn_close_text.as_ptr());
        gtk_widget_set_name(btn_close, btn_sec_name.as_ptr());
        g_signal_connect_data(
            btn_close,
            sig_clicked.as_ptr(),
            Some(on_close_clicked),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_end(act_box, btn_close, 0, 0, 0);

        gtk_box_pack_start(done_root, act_box, 0, 0, 4);

        gtk_widget_show_all(win);
        gtk_main();
    }
}
