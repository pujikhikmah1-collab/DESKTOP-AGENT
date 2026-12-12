use crate::gtk_sys::*;
use std::ffi::{c_void, CString};
use std::process::Command;
use std::ptr;

static mut SELECTED_RES_INDEX: i32 = 0; // 0: 1080p, 1: 2k, 2: 4k, 3: native
static mut SELECTED_MODE_INDEX: i32 = 0; // 0: crop, 1: fit
static mut SELECTED_FPS_INDEX: i32 = 0; // 0: 60fps, 1: 30fps
static mut SELECTED_AUDIO_INDEX: i32 = 0; // 0: desktop, 1: both, 2: mic, 3: mute
static mut DIALOG_WINDOW: *mut c_void = ptr::null_mut();

unsafe extern "C" fn on_res_changed(btn: *mut c_void, data: *mut c_void) {
    if gtk_toggle_button_get_active(btn) == 1 {
        SELECTED_RES_INDEX = data as i32;
    }
}

unsafe extern "C" fn on_mode_changed(btn: *mut c_void, data: *mut c_void) {
    if gtk_toggle_button_get_active(btn) == 1 {
        SELECTED_MODE_INDEX = data as i32;
    }
}

unsafe extern "C" fn on_fps_changed(btn: *mut c_void, data: *mut c_void) {
    if gtk_toggle_button_get_active(btn) == 1 {
        SELECTED_FPS_INDEX = data as i32;
    }
}

unsafe extern "C" fn on_audio_changed(btn: *mut c_void, data: *mut c_void) {
    if gtk_toggle_button_get_active(btn) == 1 {
        SELECTED_AUDIO_INDEX = data as i32;
    }
}

unsafe extern "C" fn on_cancel_clicked(_btn: *mut c_void, _data: *mut c_void) {
    if !DIALOG_WINDOW.is_null() {
        gtk_widget_destroy(DIALOG_WINDOW);
        DIALOG_WINDOW = ptr::null_mut();
    }
    gtk_main_quit();
}

unsafe extern "C" fn on_start_clicked(_btn: *mut c_void, _data: *mut c_void) {
    let res = match SELECTED_RES_INDEX {
        1 => "2k",
        2 => "4k",
        3 => "native",
        _ => "1080p",
    };

    let mode = match SELECTED_MODE_INDEX {
        1 => "fit",
        _ => "crop",
    };

    let fps = match SELECTED_FPS_INDEX {
        1 => "30",
        _ => "60",
    };

    let audio = match SELECTED_AUDIO_INDEX {
        1 => "both",
        2 => "mic",
        3 => "mute",
        _ => "desktop",
    };

    // Close window
    if !DIALOG_WINDOW.is_null() {
        gtk_widget_destroy(DIALOG_WINDOW);
        DIALOG_WINDOW = ptr::null_mut();
    }

    // Spawn recording daemon
    let current_exe = std::env::current_exe().unwrap_or_else(|_| "flowork-rec".into());
    let _ = Command::new(current_exe)
        .args([
            "--start",
            "--resolution", res,
            "--mode", mode,
            "--fps", fps,
            "--audio", audio,
        ])
        .spawn();

    gtk_main_quit();
}

pub fn show_selection_dialog() {
    unsafe {
        gtk_init(ptr::null_mut(), ptr::null_mut());

        // Apply Pure Optical Crystal Glass CSS
        let css = CString::new(
            r#"
            * {
                all: unset;
                font-family: 'JetBrains Mono', 'Inter', -apple-system, sans-serif;
            }
            window {
                background-color: transparent;
            }
            #dialog_root {
                background-color: #0b111e;
                border: 1.5px solid rgba(0, 242, 254, 0.45);
                border-radius: 18px;
                padding: 16px 20px;
                box-shadow: 0 16px 48px rgba(0, 0, 0, 0.95), 0 0 24px rgba(0, 242, 254, 0.15);
            }
            #card_box {
                background-color: rgba(255, 255, 255, 0.025);
                border: 1px solid rgba(255, 255, 255, 0.07);
                border-radius: 12px;
                padding: 8px 12px;
            }
            #hw_badge {
                background-color: rgba(0, 242, 254, 0.1);
                border: 1px solid rgba(0, 242, 254, 0.35);
                border-radius: 9999px;
                padding: 3px 10px;
            }
            radiobutton {
                background-color: rgba(255, 255, 255, 0.03);
                border: 1px solid rgba(255, 255, 255, 0.07);
                border-radius: 8px;
                padding: 6px 12px;
                margin: 2px 0;
                color: #cbd5e1;
                font-size: 11px;
                font-weight: 500;
            }
            radiobutton:hover {
                background-color: rgba(255, 255, 255, 0.07);
                border-color: rgba(0, 242, 254, 0.4);
                color: #ffffff;
            }
            radiobutton:checked {
                background-color: rgba(0, 242, 254, 0.12);
                border: 1.5px solid #00f2fe;
                box-shadow: 0 0 12px rgba(0, 242, 254, 0.22);
                color: #ffffff;
                font-weight: bold;
            }
            radiobutton radio {
                -gtk-icon-source: none;
                border-radius: 9999px;
                border: 2px solid rgba(255, 255, 255, 0.35);
                min-width: 13px;
                min-height: 13px;
                margin-right: 9px;
                background-color: transparent;
            }
            radiobutton radio:checked {
                background-color: #00f2fe;
                border-color: #00f2fe;
                box-shadow: 0 0 8px #00f2fe;
            }
            button#btn_dialog_close {
                background-color: rgba(255, 255, 255, 0.08);
                border: 1px solid rgba(255, 255, 255, 0.16);
                border-radius: 9999px;
                color: #94a3b8;
                font-size: 11px;
                font-weight: bold;
                padding: 4px 10px;
            }
            button#btn_dialog_close:hover {
                background-color: #ff3b30;
                border-color: #ff3b30;
                color: #ffffff;
            }
            button#btn_cancel {
                background-color: rgba(255, 255, 255, 0.06);
                border: 1px solid rgba(255, 255, 255, 0.15);
                border-radius: 10px;
                color: #cbd5e1;
                font-size: 11px;
                font-weight: 700;
                padding: 9px 22px;
            }
            button#btn_cancel:hover {
                background-color: rgba(255, 255, 255, 0.12);
                color: #ffffff;
                border-color: rgba(255, 255, 255, 0.3);
            }
            button#btn_start {
                background-image: linear-gradient(135deg, #00f2fe 0%, #4facfe 100%);
                border: none;
                border-radius: 10px;
                color: #040914;
                font-size: 12px;
                font-weight: 800;
                padding: 9px 26px;
                box-shadow: 0 4px 18px rgba(0, 242, 254, 0.45);
            }
            button#btn_start:hover {
                background-image: linear-gradient(135deg, #4facfe 0%, #00f2fe 100%);
                box-shadow: 0 4px 24px rgba(0, 242, 254, 0.7);
            }
            "#,
        )
        .unwrap();

        let css_prov = gtk_css_provider_new();
        gtk_css_provider_load_from_data(css_prov, css.as_ptr() as *const u8, -1, ptr::null_mut());
        let screen = gdk_screen_get_default();
        gtk_style_context_add_provider_for_screen(screen, css_prov, 800);

        // Create Main Dialog Window (Frameless with RGBA Visual)
        let win = gtk_window_new(0); // GTK_WINDOW_TOPLEVEL
        DIALOG_WINDOW = win;
        let title = CString::new("Flowork Screen Studio").unwrap();
        gtk_window_set_title(win, title.as_ptr());
        gtk_window_set_decorated(win, 0); // Frameless Pure Optical Crystal
        gtk_window_set_keep_above(win, 1);
        gtk_window_set_position(win, 1); // GTK_WIN_POS_CENTER
        gtk_window_set_default_size(win, 540, 540);

        // Enable RGBA visual for smooth rounded corners
        let visual = gdk_screen_get_rgba_visual(screen);
        if !visual.is_null() {
            gtk_widget_set_visual(win, visual);
        }

        let dialog_root = gtk_box_new(1, 10); // VERTICAL
        let dialog_root_name = CString::new("dialog_root").unwrap();
        gtk_widget_set_name(dialog_root, dialog_root_name.as_ptr());
        gtk_container_add(win, dialog_root);

        // 1. Custom Header Bar
        let header_box = gtk_box_new(0, 10); // HORIZONTAL
        let title_box = gtk_box_new(1, 2);

        let title_lbl = gtk_label_new(ptr::null());
        let title_markup = CString::new(
            "<span font_desc='JetBrains Mono 13' weight='heavy' foreground='#ffffff'>FLOWORK </span><span font_desc='JetBrains Mono 13' weight='heavy' foreground='#00f2fe'>SCREEN STUDIO</span>",
        )
        .unwrap();
        gtk_label_set_markup(title_lbl, title_markup.as_ptr());
        gtk_label_set_xalign(title_lbl, 0.0);
        gtk_box_pack_start(title_box, title_lbl, 0, 0, 0);

        let sub_lbl = gtk_label_new(ptr::null());
        let sub_markup = CString::new(
            "<span font_desc='Inter 9' foreground='#94a3b8'>Ultra-HD Screen &amp; Multi-Channel Audio Recording</span>",
        )
        .unwrap();
        gtk_label_set_markup(sub_lbl, sub_markup.as_ptr());
        gtk_label_set_xalign(sub_lbl, 0.0);
        gtk_box_pack_start(title_box, sub_lbl, 0, 0, 0);

        gtk_box_pack_start(header_box, title_box, 1, 1, 0);

        // Hardware Acceleration Badge
        let hw_box = gtk_box_new(0, 0);
        let hw_box_name = CString::new("hw_badge").unwrap();
        gtk_widget_set_name(hw_box, hw_box_name.as_ptr());
        let hw_lbl = gtk_label_new(ptr::null());
        let hw_markup = CString::new(
            "<span font_desc='JetBrains Mono 9' weight='bold' foreground='#38ef7d'>NVENC RTX 4060</span>",
        )
        .unwrap();
        gtk_label_set_markup(hw_lbl, hw_markup.as_ptr());
        gtk_box_pack_start(hw_box, hw_lbl, 0, 0, 0);
        gtk_box_pack_start(header_box, hw_box, 0, 0, 4);

        // Close button (X)
        let close_lbl = CString::new("✕").unwrap();
        let close_btn = gtk_button_new_with_label(close_lbl.as_ptr());
        let close_btn_name = CString::new("btn_dialog_close").unwrap();
        gtk_widget_set_name(close_btn, close_btn_name.as_ptr());
        let sig_clicked = CString::new("clicked").unwrap();
        g_signal_connect_data(
            close_btn,
            sig_clicked.as_ptr(),
            Some(on_cancel_clicked),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_start(header_box, close_btn, 0, 0, 0);

        gtk_box_pack_start(dialog_root, header_box, 0, 0, 2);

        // 2. SECTION 1: Resolution Selection Cards
        let res_box = gtk_box_new(1, 4);
        let card_box_name = CString::new("card_box").unwrap();
        gtk_widget_set_name(res_box, card_box_name.as_ptr());

        let res_lbl = gtk_label_new(ptr::null());
        let res_lbl_text = CString::new(
            "<span font_desc='JetBrains Mono 10' weight='bold' foreground='#4facfe'>PILIH RESOLUSI (TARGET RESOLUTION)</span>",
        )
        .unwrap();
        gtk_label_set_markup(res_lbl, res_lbl_text.as_ptr());
        gtk_label_set_xalign(res_lbl, 0.0);
        gtk_box_pack_start(res_box, res_lbl, 0, 0, 2);

        let sig_toggled = CString::new("toggled").unwrap();

        // 1080p
        let r1080_text = CString::new("1080p Full HD (1920x1080)   •  YouTube Standard (Fast & Crisp)").unwrap();
        let r1080 = gtk_radio_button_new_with_label(ptr::null_mut(), r1080_text.as_ptr());
        g_signal_connect_data(
            r1080,
            sig_toggled.as_ptr(),
            Some(on_res_changed),
            0 as *mut c_void,
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_start(res_box, r1080, 0, 0, 1);

        // 2K
        let r2k_text = CString::new("2K Quad HD (2560x1440)   •  High Definition QHD (Recommended)").unwrap();
        let r2k = gtk_radio_button_new_with_label_from_widget(r1080, r2k_text.as_ptr());
        g_signal_connect_data(
            r2k,
            sig_toggled.as_ptr(),
            Some(on_res_changed),
            1 as *mut c_void,
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_start(res_box, r2k, 0, 0, 1);

        // 4K
        let r4k_text = CString::new("4K Ultra HD (3840x2160)   •  Cinematic Master UHD").unwrap();
        let r4k = gtk_radio_button_new_with_label_from_widget(r1080, r4k_text.as_ptr());
        g_signal_connect_data(
            r4k,
            sig_toggled.as_ptr(),
            Some(on_res_changed),
            2 as *mut c_void,
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_start(res_box, r4k, 0, 0, 1);

        // Native
        let rnat_text = CString::new("Native Display (2560x1080)   •  True Ultra-Wide Pixel Ratio").unwrap();
        let rnat = gtk_radio_button_new_with_label_from_widget(r1080, rnat_text.as_ptr());
        g_signal_connect_data(
            rnat,
            sig_toggled.as_ptr(),
            Some(on_res_changed),
            3 as *mut c_void,
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_start(res_box, rnat, 0, 0, 1);

        gtk_box_pack_start(dialog_root, res_box, 0, 0, 2);

        // 3. SECTION 2: Viewport Mode & Frame Rate (Two Columns)
        let row_box = gtk_box_new(0, 10);
        gtk_box_set_homogeneous(row_box, 1);

        // Framing Box
        let frame_box = gtk_box_new(1, 4);
        gtk_widget_set_name(frame_box, card_box_name.as_ptr());
        let frame_lbl = gtk_label_new(ptr::null());
        let frame_lbl_text = CString::new(
            "<span font_desc='JetBrains Mono 10' weight='bold' foreground='#4facfe'>VIEWPORT FRAMING</span>",
        )
        .unwrap();
        gtk_label_set_markup(frame_lbl, frame_lbl_text.as_ptr());
        gtk_label_set_xalign(frame_lbl, 0.0);
        gtk_box_pack_start(frame_box, frame_lbl, 0, 0, 2);

        let f_crop_text = CString::new("Center 16:9 (No Bars)").unwrap();
        let f_crop = gtk_radio_button_new_with_label(ptr::null_mut(), f_crop_text.as_ptr());
        g_signal_connect_data(
            f_crop,
            sig_toggled.as_ptr(),
            Some(on_mode_changed),
            0 as *mut c_void,
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_start(frame_box, f_crop, 0, 0, 1);

        let f_fit_text = CString::new("Fit Whole Screen").unwrap();
        let f_fit = gtk_radio_button_new_with_label_from_widget(f_crop, f_fit_text.as_ptr());
        g_signal_connect_data(
            f_fit,
            sig_toggled.as_ptr(),
            Some(on_mode_changed),
            1 as *mut c_void,
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_start(frame_box, f_fit, 0, 0, 1);
        gtk_box_pack_start(row_box, frame_box, 1, 1, 0);

        // FPS Box
        let fps_box = gtk_box_new(1, 4);
        gtk_widget_set_name(fps_box, card_box_name.as_ptr());
        let fps_lbl = gtk_label_new(ptr::null());
        let fps_lbl_text = CString::new(
            "<span font_desc='JetBrains Mono 10' weight='bold' foreground='#4facfe'>FRAME RATE</span>",
        )
        .unwrap();
        gtk_label_set_markup(fps_lbl, fps_lbl_text.as_ptr());
        gtk_label_set_xalign(fps_lbl, 0.0);
        gtk_box_pack_start(fps_box, fps_lbl, 0, 0, 2);

        let fps60_text = CString::new("60 FPS (Silky Smooth)").unwrap();
        let fps60 = gtk_radio_button_new_with_label(ptr::null_mut(), fps60_text.as_ptr());
        g_signal_connect_data(
            fps60,
            sig_toggled.as_ptr(),
            Some(on_fps_changed),
            0 as *mut c_void,
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_start(fps_box, fps60, 0, 0, 1);

        let fps30_text = CString::new("30 FPS (Standard / Eco)").unwrap();
        let fps30 = gtk_radio_button_new_with_label_from_widget(fps60, fps30_text.as_ptr());
        g_signal_connect_data(
            fps30,
            sig_toggled.as_ptr(),
            Some(on_fps_changed),
            1 as *mut c_void,
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_start(fps_box, fps30, 0, 0, 1);
        gtk_box_pack_start(row_box, fps_box, 1, 1, 0);

        gtk_box_pack_start(dialog_root, row_box, 0, 0, 2);

        // 4. SECTION 3: Audio Source
        let audio_box = gtk_box_new(1, 4);
        gtk_widget_set_name(audio_box, card_box_name.as_ptr());
        let audio_lbl = gtk_label_new(ptr::null());
        let audio_lbl_text = CString::new(
            "<span font_desc='JetBrains Mono 10' weight='bold' foreground='#4facfe'>SUMBER AUDIO (AUDIO CHANNELS)</span>",
        )
        .unwrap();
        gtk_label_set_markup(audio_lbl, audio_lbl_text.as_ptr());
        gtk_label_set_xalign(audio_lbl, 0.0);
        gtk_box_pack_start(audio_box, audio_lbl, 0, 0, 2);

        // 2-column grid for audio options
        let audio_grid = gtk_box_new(0, 8);
        gtk_box_set_homogeneous(audio_grid, 1);

        let a_col1 = gtk_box_new(1, 2);
        let a_col2 = gtk_box_new(1, 2);

        let a_desk_text = CString::new("Desktop Sound (System/Apps)").unwrap();
        let a_desk = gtk_radio_button_new_with_label(ptr::null_mut(), a_desk_text.as_ptr());
        g_signal_connect_data(
            a_desk,
            sig_toggled.as_ptr(),
            Some(on_audio_changed),
            0 as *mut c_void,
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_start(a_col1, a_desk, 0, 0, 1);

        let a_both_text = CString::new("Desktop + Microphone").unwrap();
        let a_both = gtk_radio_button_new_with_label_from_widget(a_desk, a_both_text.as_ptr());
        g_signal_connect_data(
            a_both,
            sig_toggled.as_ptr(),
            Some(on_audio_changed),
            1 as *mut c_void,
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_start(a_col1, a_both, 0, 0, 1);

        let a_mic_text = CString::new("Microphone Only").unwrap();
        let a_mic = gtk_radio_button_new_with_label_from_widget(a_desk, a_mic_text.as_ptr());
        g_signal_connect_data(
            a_mic,
            sig_toggled.as_ptr(),
            Some(on_audio_changed),
            2 as *mut c_void,
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_start(a_col2, a_mic, 0, 0, 1);

        let a_mute_text = CString::new("Mute (Silent Video)").unwrap();
        let a_mute = gtk_radio_button_new_with_label_from_widget(a_desk, a_mute_text.as_ptr());
        g_signal_connect_data(
            a_mute,
            sig_toggled.as_ptr(),
            Some(on_audio_changed),
            3 as *mut c_void,
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_start(a_col2, a_mute, 0, 0, 1);

        gtk_box_pack_start(audio_grid, a_col1, 1, 1, 0);
        gtk_box_pack_start(audio_grid, a_col2, 1, 1, 0);
        gtk_box_pack_start(audio_box, audio_grid, 0, 0, 2);

        gtk_box_pack_start(dialog_root, audio_box, 0, 0, 2);

        // 5. Action Footer Buttons
        let action_box = gtk_box_new(0, 12);
        let btn_cancel_text = CString::new("BATAL").unwrap();
        let btn_cancel = gtk_button_new_with_label(btn_cancel_text.as_ptr());
        let cancel_id = CString::new("btn_cancel").unwrap();
        gtk_widget_set_name(btn_cancel, cancel_id.as_ptr());
        g_signal_connect_data(
            btn_cancel,
            sig_clicked.as_ptr(),
            Some(on_cancel_clicked),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_end(action_box, btn_cancel, 0, 0, 0);

        let btn_start_text = CString::new("● MULAI MEREKAM").unwrap();
        let btn_start = gtk_button_new_with_label(btn_start_text.as_ptr());
        let start_id = CString::new("btn_start").unwrap();
        gtk_widget_set_name(btn_start, start_id.as_ptr());
        g_signal_connect_data(
            btn_start,
            sig_clicked.as_ptr(),
            Some(on_start_clicked),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_end(action_box, btn_start, 0, 0, 0);

        gtk_box_pack_start(dialog_root, action_box, 0, 0, 6);

        gtk_widget_show_all(win);
        gtk_main();
    }
}
