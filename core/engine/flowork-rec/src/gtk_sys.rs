#![allow(dead_code)]
use std::ffi::{c_char, c_void};

#[link(name = "gtk-3")]
#[link(name = "gdk-3")]
#[link(name = "gobject-2.0")]
#[link(name = "glib-2.0")]
extern "C" {
    pub fn gtk_init(argc: *mut i32, argv: *mut *mut *mut c_char);
    pub fn gtk_main();
    pub fn gtk_main_quit();
    pub fn gtk_main_iteration_do(blocking: i32) -> i32;

    pub fn gtk_window_new(window_type: i32) -> *mut c_void;
    pub fn gtk_window_set_title(window: *mut c_void, title: *const c_char);
    pub fn gtk_window_set_position(window: *mut c_void, position: i32);
    pub fn gtk_window_set_default_size(window: *mut c_void, width: i32, height: i32);
    pub fn gtk_window_set_decorated(window: *mut c_void, setting: i32);
    pub fn gtk_window_set_resizable(window: *mut c_void, resizable: i32);
    pub fn gtk_window_set_keep_above(window: *mut c_void, setting: i32);
    pub fn gtk_window_set_skip_taskbar_hint(window: *mut c_void, setting: i32);
    pub fn gtk_window_set_skip_pager_hint(window: *mut c_void, setting: i32);
    pub fn gtk_window_move(window: *mut c_void, x: i32, y: i32);
    pub fn gtk_window_set_type_hint(window: *mut c_void, hint: i32);

    pub fn gtk_box_new(orientation: i32, spacing: i32) -> *mut c_void;
    pub fn gtk_box_pack_start(box_w: *mut c_void, child: *mut c_void, expand: i32, fill: i32, padding: u32);
    pub fn gtk_box_pack_end(box_w: *mut c_void, child: *mut c_void, expand: i32, fill: i32, padding: u32);
    pub fn gtk_container_add(container: *mut c_void, widget: *mut c_void);
    pub fn gtk_container_set_border_width(container: *mut c_void, border_width: u32);

    pub fn gtk_label_new(text: *const c_char) -> *mut c_void;
    pub fn gtk_label_set_markup(label: *mut c_void, markup: *const c_char);
    pub fn gtk_label_set_xalign(label: *mut c_void, xalign: f32);

    pub fn gtk_button_new_with_label(label: *const c_char) -> *mut c_void;
    pub fn gtk_button_new() -> *mut c_void;

    pub fn gtk_radio_button_new_with_label(group: *mut c_void, label: *const c_char) -> *mut c_void;
    pub fn gtk_radio_button_new_with_label_from_widget(radio_group_member: *mut c_void, label: *const c_char) -> *mut c_void;
    pub fn gtk_radio_button_get_group(radio_button: *mut c_void) -> *mut c_void;
    pub fn gtk_toggle_button_get_active(toggle_button: *mut c_void) -> i32;
    pub fn gtk_toggle_button_set_active(toggle_button: *mut c_void, is_active: i32);

    pub fn gtk_combo_box_text_new() -> *mut c_void;
    pub fn gtk_combo_box_text_append_text(combo: *mut c_void, text: *const c_char);
    pub fn gtk_combo_box_set_active(combo: *mut c_void, index: i32);
    pub fn gtk_combo_box_get_active(combo: *mut c_void) -> i32;

    pub fn gtk_css_provider_new() -> *mut c_void;
    pub fn gtk_css_provider_load_from_data(css: *mut c_void, data: *const u8, length: isize, error: *mut *mut c_void) -> i32;
    pub fn gtk_style_context_add_provider_for_screen(screen: *mut c_void, provider: *mut c_void, priority: u32);
    pub fn gdk_screen_get_default() -> *mut c_void;
    pub fn gdk_screen_get_rgba_visual(screen: *mut c_void) -> *mut c_void;
    pub fn gdk_screen_get_width(screen: *mut c_void) -> i32;
    pub fn gdk_screen_get_height(screen: *mut c_void) -> i32;
    pub fn gtk_widget_set_visual(widget: *mut c_void, visual: *mut c_void);
    pub fn gtk_widget_set_app_paintable(widget: *mut c_void, paintable: i32);
    pub fn gtk_box_set_homogeneous(box_w: *mut c_void, homogeneous: i32);
    pub fn gtk_widget_set_hexpand(widget: *mut c_void, expand: i32);
    pub fn gtk_separator_new(orientation: i32) -> *mut c_void;

    pub fn gtk_widget_show_all(widget: *mut c_void);
    pub fn gtk_widget_destroy(widget: *mut c_void);
    pub fn gtk_widget_set_name(widget: *mut c_void, name: *const c_char);
    pub fn gtk_widget_set_size_request(widget: *mut c_void, width: i32, height: i32);
    pub fn gtk_widget_set_margin_start(widget: *mut c_void, margin: i32);
    pub fn gtk_widget_set_margin_end(widget: *mut c_void, margin: i32);
    pub fn gtk_widget_set_margin_top(widget: *mut c_void, margin: i32);
    pub fn gtk_widget_set_margin_bottom(widget: *mut c_void, margin: i32);

    pub fn g_signal_connect_data(
        instance: *mut c_void,
        detailed_signal: *const c_char,
        c_handler: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
        data: *mut c_void,
        destroy_data: *mut c_void,
        connect_flags: i32,
    ) -> u64;

    pub fn g_timeout_add(
        interval: u32,
        function: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
        data: *mut c_void,
    ) -> u32;
}
