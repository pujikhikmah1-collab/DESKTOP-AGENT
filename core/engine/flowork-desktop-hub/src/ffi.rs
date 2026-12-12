// 👑 FLOWORK OS — SOVEREIGN DESKTOP ENGINE (FLOWORKOS.COM)
// Contributor: floworkos@gmail.com
#![allow(dead_code)]
#![allow(non_camel_case_types)]
#![allow(non_snake_case)]

use std::ffi::{c_char, c_double, c_int, c_uint, c_void};

pub const GTK_WINDOW_TOPLEVEL: c_int = 0;
pub const GDK_WINDOW_TYPE_HINT_DESKTOP: c_int = 5;
pub const GDK_WINDOW_TYPE_HINT_NORMAL: c_int = 0;
pub const GDK_WINDOW_TYPE_HINT_DOCK: c_int = 2;

pub const CAIRO_OPERATOR_CLEAR: c_int = 0;
pub const CAIRO_OPERATOR_SOURCE: c_int = 1;
pub const CAIRO_OPERATOR_OVER: c_int = 2;
pub const CAIRO_OPERATOR_SCREEN: c_int = 15;

pub const CAIRO_LINE_CAP_BUTT: c_int = 0;
pub const CAIRO_LINE_CAP_ROUND: c_int = 1;
pub const CAIRO_LINE_CAP_SQUARE: c_int = 2;

pub const CAIRO_FONT_SLANT_NORMAL: c_int = 0;
pub const CAIRO_FONT_WEIGHT_NORMAL: c_int = 0;
pub const CAIRO_FONT_WEIGHT_BOLD: c_int = 1;

pub const GDK_BUTTON_PRESS_MASK: c_int = 1 << 8;
pub const GDK_BUTTON_RELEASE_MASK: c_int = 1 << 9;
pub const GDK_POINTER_MOTION_MASK: c_int = 1 << 2;
pub const GDK_BUTTON1_MOTION_MASK: c_int = 1 << 5;
pub const GDK_ENTER_NOTIFY_MASK: c_int = 1 << 12;
pub const GDK_LEAVE_NOTIFY_MASK: c_int = 1 << 13;
pub const GDK_SCROLL_MASK: c_int = 1 << 21;
pub const GDK_SMOOTH_SCROLL_MASK: c_int = 1 << 23;

pub const GDK_SCROLL_UP: c_int = 0;
pub const GDK_SCROLL_DOWN: c_int = 1;
pub const GDK_SCROLL_LEFT: c_int = 2;
pub const GDK_SCROLL_RIGHT: c_int = 3;
pub const GDK_SCROLL_SMOOTH: c_int = 4;

#[repr(C)]
pub struct cairo_text_extents_t {
    pub x_bearing: c_double,
    pub y_bearing: c_double,
    pub width: c_double,
    pub height: c_double,
    pub x_advance: c_double,
    pub y_advance: c_double,
}

#[repr(C)]
pub struct cairo_matrix_t {
    pub xx: c_double,
    pub yx: c_double,
    pub xy: c_double,
    pub yy: c_double,
    pub x0: c_double,
    pub y0: c_double,
}

#[repr(C)]
pub struct cairo_rectangle_int_t {
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct GdkEventMotion {
    pub r#type: c_int,
    pub window: *mut c_void,
    pub send_event: i8,
    pub time: u32,
    pub x: c_double,
    pub y: c_double,
    pub axes: *mut c_double,
    pub state: c_uint,
    pub is_hint: i16,
    pub device: *mut c_void,
    pub x_root: c_double,
    pub y_root: c_double,
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct GdkEventButton {
    pub r#type: c_int,
    pub window: *mut c_void,
    pub send_event: i8,
    pub time: u32,
    pub x: c_double,
    pub y: c_double,
    pub axes: *mut c_double,
    pub state: c_uint,
    pub button: c_uint,
    pub device: *mut c_void,
    pub x_root: c_double,
    pub y_root: c_double,
}

#[repr(C)]
pub struct GdkEventScroll {
    pub r#type: c_int,
    pub window: *mut c_void,
    pub send_event: i8,
    pub time: u32,
    pub x: c_double,
    pub y: c_double,
    pub state: c_uint,
    pub direction: c_int,
    pub device: *mut c_void,
    pub x_root: c_double,
    pub y_root: c_double,
    pub delta_x: c_double,
    pub delta_y: c_double,
    pub is_stop: c_uint,
}

#[link(name = "gtk-3")]
#[link(name = "gdk-3")]
#[link(name = "gdk_pixbuf-2.0")]
#[link(name = "cairo")]
#[link(name = "gobject-2.0")]
#[link(name = "glib-2.0")]
#[link(name = "X11")]
#[link(name = "Xext")]
extern "C" {
    // GTK core
    pub fn gtk_init(argc: *mut c_int, argv: *mut *mut *mut c_char);
    pub fn gtk_main();
    pub fn gtk_main_quit();
    pub fn gtk_window_new(window_type: c_int) -> *mut c_void;
    pub fn gtk_window_set_title(window: *mut c_void, title: *const c_char);
    pub fn gtk_window_set_default_size(window: *mut c_void, width: c_int, height: c_int);
    pub fn gtk_window_get_position(window: *mut c_void, x: *mut c_int, y: *mut c_int);
    pub fn gtk_window_set_decorated(window: *mut c_void, setting: c_int);
    pub fn gtk_widget_set_app_paintable(widget: *mut c_void, setting: c_int);
    pub fn gtk_window_set_skip_taskbar_hint(window: *mut c_void, setting: c_int);
    pub fn gtk_window_set_skip_pager_hint(window: *mut c_void, setting: c_int);
    pub fn gtk_window_set_accept_focus(window: *mut c_void, setting: c_int);
    pub fn gtk_window_set_keep_below(window: *mut c_void, setting: c_int);
    pub fn gtk_window_set_type_hint(window: *mut c_void, hint: c_int);
    pub fn gtk_window_stick(window: *mut c_void);
    pub fn gtk_window_move(window: *mut c_void, x: c_int, y: c_int);
    pub fn gtk_window_resize(window: *mut c_void, width: c_int, height: c_int);
    pub fn gtk_widget_show_all(widget: *mut c_void);
    pub fn gtk_widget_queue_draw(widget: *mut c_void);
    pub fn gtk_widget_queue_draw_area(
        widget: *mut c_void,
        x: c_int,
        y: c_int,
        width: c_int,
        height: c_int,
    );
    pub fn gtk_widget_set_visual(widget: *mut c_void, visual: *mut c_void);
    pub fn gtk_widget_get_screen(widget: *mut c_void) -> *mut c_void;
    pub fn gtk_widget_get_window(widget: *mut c_void) -> *mut c_void;
    pub fn gtk_icon_theme_get_default() -> *mut c_void;
    pub fn gtk_icon_theme_load_icon(
        icon_theme: *mut c_void,
        icon_name: *const c_char,
        size: c_int,
        flags: c_int,
        error: *mut *mut c_void,
    ) -> *mut c_void;
    pub fn gtk_clipboard_get(selection: *mut c_void) -> *mut c_void;
    pub fn gtk_clipboard_set_text(clipboard: *mut c_void, text: *const c_char, len: c_int);
    pub fn gtk_clipboard_store(clipboard: *mut c_void);
    pub fn gdk_window_get_origin(window: *mut c_void, x: *mut c_int, y: *mut c_int) -> c_int;
    pub fn gtk_widget_add_events(widget: *mut c_void, events: c_int);
    pub fn gtk_widget_destroy(widget: *mut c_void);

    // GDK core
    pub fn gdk_atom_intern_static_string(atom_name: *const c_char) -> *mut c_void;
    pub fn gdk_screen_get_default() -> *mut c_void;
    pub fn gdk_screen_get_rgba_visual(screen: *mut c_void) -> *mut c_void;
    pub fn gdk_screen_get_root_window(screen: *mut c_void) -> *mut c_void;
    pub fn gdk_cairo_set_source_pixbuf(
        cr: *mut c_void,
        pixbuf: *mut c_void,
        pixbuf_x: c_double,
        pixbuf_y: c_double,
    );
    pub fn gdk_pixbuf_new_from_file_at_scale(
        filename: *const c_char,
        width: c_int,
        height: c_int,
        preserve_aspect_ratio: c_int,
        error: *mut *mut c_void,
    ) -> *mut c_void;
    pub fn gdk_pixbuf_get_width(pixbuf: *mut c_void) -> c_int;
    pub fn gdk_pixbuf_get_height(pixbuf: *mut c_void) -> c_int;
    pub fn g_object_unref(object: *mut c_void);
    pub fn gdk_screen_get_width(screen: *mut c_void) -> c_int;
    pub fn gdk_screen_get_height(screen: *mut c_void) -> c_int;
    pub fn gdk_window_lower(window: *mut c_void);
    pub fn gdk_window_input_shape_combine_region(
        window: *mut c_void,
        shape: *mut c_void,
        offset_x: c_int,
        offset_y: c_int,
    );
    pub fn gdk_x11_window_get_xid(window: *mut c_void) -> c_ulong;
    pub fn gdk_x11_display_get_xdisplay(display: *mut c_void) -> *mut c_void;
    pub fn gdk_display_get_default() -> *mut c_void;
    pub fn gdk_display_get_name(display: *mut c_void) -> *const c_char;
    pub fn XQueryPointer(
        display: *mut c_void,
        window: c_ulong,
        root_return: *mut c_ulong,
        child_return: *mut c_ulong,
        root_x_return: *mut c_int,
        root_y_return: *mut c_int,
        window_x_return: *mut c_int,
        window_y_return: *mut c_int,
        mask_return: *mut c_uint,
    ) -> c_int;
    pub fn XFlush(display: *mut c_void) -> c_int;

    // Cairo
    pub fn cairo_save(cr: *mut c_void);
    pub fn cairo_restore(cr: *mut c_void);
    pub fn cairo_set_operator(cr: *mut c_void, op: c_int);
    pub fn cairo_set_source_rgba(
        cr: *mut c_void,
        r: c_double,
        g: c_double,
        b: c_double,
        a: c_double,
    );
    pub fn cairo_set_source_rgb(cr: *mut c_void, r: c_double, g: c_double, b: c_double);
    pub fn cairo_set_line_width(cr: *mut c_void, width: c_double);
    pub fn cairo_set_line_cap(cr: *mut c_void, cap: c_int);
    pub fn cairo_set_dash(
        cr: *mut c_void,
        dashes: *const c_double,
        num_dashes: c_int,
        offset: c_double,
    );
    pub fn cairo_stroke(cr: *mut c_void);
    pub fn cairo_stroke_preserve(cr: *mut c_void);
    pub fn cairo_fill(cr: *mut c_void);
    pub fn cairo_fill_preserve(cr: *mut c_void);
    pub fn cairo_paint(cr: *mut c_void);
    pub fn cairo_paint_with_alpha(cr: *mut c_void, alpha: c_double);
    pub fn cairo_arc(
        cr: *mut c_void,
        xc: c_double,
        yc: c_double,
        radius: c_double,
        a1: c_double,
        a2: c_double,
    );
    pub fn cairo_arc_negative(
        cr: *mut c_void,
        xc: c_double,
        yc: c_double,
        radius: c_double,
        a1: c_double,
        a2: c_double,
    );
    pub fn cairo_clip(cr: *mut c_void);
    pub fn cairo_clip_extents(
        cr: *mut c_void,
        x1: *mut c_double,
        y1: *mut c_double,
        x2: *mut c_double,
        y2: *mut c_double,
    );
    pub fn cairo_rectangle(
        cr: *mut c_void,
        x: c_double,
        y: c_double,
        width: c_double,
        height: c_double,
    );
    pub fn cairo_move_to(cr: *mut c_void, x: c_double, y: c_double);
    pub fn cairo_line_to(cr: *mut c_void, x: c_double, y: c_double);
    pub fn cairo_curve_to(
        cr: *mut c_void,
        x1: c_double,
        y1: c_double,
        x2: c_double,
        y2: c_double,
        x3: c_double,
        y3: c_double,
    );
    pub fn cairo_new_path(cr: *mut c_void);
    pub fn cairo_close_path(cr: *mut c_void);
    pub fn cairo_translate(cr: *mut c_void, tx: c_double, ty: c_double);
    pub fn cairo_scale(cr: *mut c_void, sx: c_double, sy: c_double);
    pub fn cairo_rotate(cr: *mut c_void, angle: c_double);
    pub fn cairo_transform(cr: *mut c_void, matrix: *const cairo_matrix_t);
    pub fn cairo_image_surface_create_from_png(filename: *const c_char) -> *mut c_void;
    pub fn cairo_image_surface_get_data(surface: *mut c_void) -> *mut u8;
    pub fn cairo_image_surface_get_stride(surface: *mut c_void) -> c_int;
    pub fn cairo_image_surface_get_width(surface: *mut c_void) -> c_int;
    pub fn cairo_image_surface_get_height(surface: *mut c_void) -> c_int;
    pub fn cairo_surface_flush(surface: *mut c_void);
    pub fn cairo_surface_status(surface: *mut c_void) -> c_int;
    pub fn cairo_status_to_string(status: c_int) -> *const c_char;
    pub fn cairo_surface_destroy(surface: *mut c_void);
    pub fn cairo_set_source_surface(
        cr: *mut c_void,
        surface: *mut c_void,
        x: c_double,
        y: c_double,
    );

    // Cairo text & font
    pub fn cairo_select_font_face(
        cr: *mut c_void,
        family: *const c_char,
        slant: c_int,
        weight: c_int,
    );
    pub fn cairo_set_font_size(cr: *mut c_void, size: c_double);
    pub fn cairo_show_text(cr: *mut c_void, utf8: *const c_char);
    pub fn cairo_text_extents(
        cr: *mut c_void,
        utf8: *const c_char,
        extents: *mut cairo_text_extents_t,
    );

    // Cairo gradients & patterns
    pub fn cairo_pattern_create_radial(
        cx0: c_double,
        cy0: c_double,
        r0: c_double,
        cx1: c_double,
        cy1: c_double,
        r1: c_double,
    ) -> *mut c_void;
    pub fn cairo_pattern_create_linear(
        x0: c_double,
        y0: c_double,
        x1: c_double,
        y1: c_double,
    ) -> *mut c_void;
    pub fn cairo_pattern_add_color_stop_rgba(
        pattern: *mut c_void,
        offset: c_double,
        r: c_double,
        g: c_double,
        b: c_double,
        a: c_double,
    );
    pub fn cairo_region_create() -> *mut c_void;
    pub fn cairo_region_union_rectangle(
        region: *mut c_void,
        rectangle: *const cairo_rectangle_int_t,
    ) -> c_int;
    pub fn cairo_region_destroy(region: *mut c_void);
    pub fn cairo_set_source(cr: *mut c_void, pattern: *mut c_void);
    pub fn cairo_pattern_destroy(pattern: *mut c_void);

    // GObject / GLib signals & timer
    pub fn g_signal_connect_data(
        instance: *mut c_void,
        detailed_signal: *const c_char,
        c_handler: Option<unsafe extern "C" fn()>,
        data: *mut c_void,
        destroy_data: *mut c_void,
        connect_flags: c_int,
    ) -> c_ulong;
    pub fn g_timeout_add(
        interval: c_uint,
        function: Option<unsafe extern "C" fn(*mut c_void) -> c_int>,
        data: *mut c_void,
    ) -> c_uint;

    // X11 Shape Extension for input pass-through
    pub fn XShapeCombineRectangles(
        display: *mut c_void,
        dest: c_ulong,
        dest_kind: c_int,
        x_off: c_int,
        y_off: c_int,
        rectangles: *const XRectangle,
        n_rects: c_int,
        op: c_int,
        ordering: c_int,
    );
}

pub type c_ulong = usize;

#[repr(C)]
pub struct XRectangle {
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
}

pub const SHAPE_BOUNDING: c_int = 0;
pub const SHAPE_CLIP: c_int = 1;
pub const SHAPE_INPUT: c_int = 2;
pub const SHAPE_SET: c_int = 0;
pub const UNSORTED: c_int = 0;
