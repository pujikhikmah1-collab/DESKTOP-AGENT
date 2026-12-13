use std::{
    collections::VecDeque,
    error::Error,
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::{fs::PermissionsExt, net::UnixListener},
    path::PathBuf,
    process::Command,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use serde_json::{json, Value};
use smithay::{
    backend::{
        allocator::dmabuf::Dmabuf,
        input::{
            AbsolutePositionEvent, Axis, AxisSource, ButtonState as BackendButtonState, Event,
            InputEvent, KeyState as BackendKeyState, KeyboardKeyEvent, PointerAxisEvent,
            PointerButtonEvent,
        },
        renderer::{
            damage::OutputDamageTracker, gles::GlesRenderer, utils::on_commit_buffer_handler,
            ImportDma, ImportEgl, ImportMemWl,
        },
        winit::{self, WinitEvent, WinitGraphicsBackend, WinitInput},
    },
    delegate_compositor, delegate_output, delegate_seat, delegate_shm, delegate_xdg_shell,
    desktop::{
        find_popup_root_surface, get_popup_toplevel_coords,
        space::{space_render_elements, Space},
        PopupKeyboardGrab, PopupKind, PopupManager, PopupPointerGrab, Window, WindowSurfaceType,
    },
    input::{
        keyboard::{FilterResult, XkbConfig},
        pointer::{
            AxisFrame, ButtonEvent, Focus, GrabStartData, MotionEvent, PointerGrab, PointerHandle,
            PointerInnerHandle, RelativeMotionEvent,
        },
        Seat, SeatHandler, SeatState,
    },
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::{
        calloop::{generic::Generic, EventLoop, Interest, Mode as CalloopMode, PostAction},
        wayland_protocols::xdg::shell::server::xdg_toplevel,
        wayland_server::{
            backend::{ClientData, ClientId, DisconnectReason},
            protocol::{wl_buffer::WlBuffer, wl_pointer, wl_surface::WlSurface},
            Client, Display, DisplayHandle, Resource,
        },
        winit::{dpi::LogicalSize, platform::pump_events::PumpStatus, window::WindowAttributes},
    },
    utils::{Logical, Point, Rectangle, Serial, Size, Transform},
    wayland::{
        buffer::BufferHandler,
        compositor::{self, CompositorClientState, CompositorHandler, CompositorState},
        dmabuf::{DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier},
        output::{OutputHandler, OutputManagerState},
        seat::WaylandFocus,
        shell::xdg::{
            PopupSurface, PositionerState, SurfaceCachedState, ToplevelSurface, XdgShellHandler,
            XdgShellState, XdgToplevelSurfaceData,
        },
        shm::{ShmHandler, ShmState},
    },
};
use tracing::{info, warn};

#[derive(Debug, Default)]
struct WaylandClientState {
    compositor_state: CompositorClientState,
}

impl ClientData for WaylandClientState {
    fn initialized(&self, _client_id: ClientId) {}

    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}

struct FloworkState {
    display_handle: DisplayHandle,
    backend: WinitGraphicsBackend<GlesRenderer>,
    compositor_state: CompositorState,
    shm_state: ShmState,
    xdg_shell_state: XdgShellState,
    dmabuf_state: DmabufState,
    _dmabuf_global: DmabufGlobal,
    _output_manager_state: OutputManagerState,
    seat_state: SeatState<Self>,
    seat: Seat<Self>,
    pointer: PointerHandle<Self>,
    popup_manager: PopupManager,
    input_serials: VecDeque<(Serial, WlSurface)>,
    output: Output,
    space: Space<Window>,
    damage_tracker: OutputDamageTracker,
    shell_pid: Option<u32>,
    window_ids: Vec<(u64, Window)>,
    next_window_id: u64,
}

struct SocketPathCleanup(PathBuf);

impl Drop for SocketPathCleanup {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.0) {
            if error.kind() != io::ErrorKind::NotFound {
                warn!("Could not remove nested shell IPC socket: {error}");
            }
        }
    }
}

struct WindowResize {
    toplevel: ToplevelSurface,
    edges: xdg_toplevel::ResizeEdge,
    initial_size: Size<i32, Logical>,
    min_size: Size<i32, Logical>,
    max_size: Size<i32, Logical>,
}

fn window_placement_geometry(
    location: Point<i32, Logical>,
    geometry: Rectangle<i32, Logical>,
    fallback_size: Size<i32, Logical>,
) -> Rectangle<i32, Logical> {
    if geometry.size.w > 0 && geometry.size.h > 0 {
        Rectangle::new(location - geometry.loc, geometry.size)
    } else {
        Rectangle::new(location, fallback_size)
    }
}

struct WindowInteractiveGrab {
    start_data: GrabStartData<FloworkState>,
    window: Window,
    initial_location: Point<i32, Logical>,
    resize: Option<WindowResize>,
}

fn resized_window_geometry(
    initial_location: Point<i32, Logical>,
    initial_size: Size<i32, Logical>,
    delta: Point<i32, Logical>,
    edges: xdg_toplevel::ResizeEdge,
    min_size: Size<i32, Logical>,
    max_size: Size<i32, Logical>,
) -> (Point<i32, Logical>, Size<i32, Logical>) {
    let resize_left = matches!(
        edges,
        xdg_toplevel::ResizeEdge::TopLeft
            | xdg_toplevel::ResizeEdge::Left
            | xdg_toplevel::ResizeEdge::BottomLeft
    );
    let resize_right = matches!(
        edges,
        xdg_toplevel::ResizeEdge::TopRight
            | xdg_toplevel::ResizeEdge::Right
            | xdg_toplevel::ResizeEdge::BottomRight
    );
    let resize_top = matches!(
        edges,
        xdg_toplevel::ResizeEdge::TopLeft
            | xdg_toplevel::ResizeEdge::Top
            | xdg_toplevel::ResizeEdge::TopRight
    );
    let resize_bottom = matches!(
        edges,
        xdg_toplevel::ResizeEdge::BottomLeft
            | xdg_toplevel::ResizeEdge::Bottom
            | xdg_toplevel::ResizeEdge::BottomRight
    );

    let width = if resize_left {
        initial_size.w.saturating_sub(delta.x)
    } else if resize_right {
        initial_size.w.saturating_add(delta.x)
    } else {
        initial_size.w
    };
    let height = if resize_top {
        initial_size.h.saturating_sub(delta.y)
    } else if resize_bottom {
        initial_size.h.saturating_add(delta.y)
    } else {
        initial_size.h
    };
    let size = constrain_window_size((width, height), min_size, max_size);
    let width = size.w;
    let height = size.h;

    let location = (
        initial_location.x
            + if resize_left {
                initial_size.w - width
            } else {
                0
            },
        initial_location.y
            + if resize_top {
                initial_size.h - height
            } else {
                0
            },
    )
        .into();
    (location, (width, height).into())
}

fn clamp_resize_dimension(size: i32, client_min: i32, client_max: i32) -> i32 {
    const MIN_WINDOW_SIZE: i32 = 64;

    let min = client_min.max(MIN_WINDOW_SIZE);
    let max = if client_max > 0 {
        client_max.max(min)
    } else {
        i32::MAX
    };
    size.clamp(min, max)
}

fn constrain_window_size(
    size: (i32, i32),
    min_size: Size<i32, Logical>,
    max_size: Size<i32, Logical>,
) -> Size<i32, Logical> {
    (
        clamp_resize_dimension(size.0, min_size.w, max_size.w),
        clamp_resize_dimension(size.1, min_size.h, max_size.h),
    )
        .into()
}

fn toplevel_size_hints(surface: &WlSurface) -> (Size<i32, Logical>, Size<i32, Logical>) {
    compositor::with_states(surface, |states| {
        let mut cached_state = states.cached_state.get::<SurfaceCachedState>();
        let current = cached_state.current();
        (current.min_size, current.max_size)
    })
}

impl PointerGrab<FloworkState> for WindowInteractiveGrab {
    fn motion(
        &mut self,
        data: &mut FloworkState,
        handle: &mut PointerInnerHandle<'_, FloworkState>,
        _focus: Option<(WlSurface, Point<f64, Logical>)>,
        event: &MotionEvent,
    ) {
        let delta = (event.location - self.start_data.location).to_i32_round();
        let location = if let Some(resize) = &self.resize {
            let (location, size) = resized_window_geometry(
                self.initial_location,
                resize.initial_size,
                delta,
                resize.edges,
                resize.min_size,
                resize.max_size,
            );
            data.space.map_element(self.window.clone(), location, false);
            resize.toplevel.with_pending_state(|state| {
                state.size = Some(size);
                state.states.set(xdg_toplevel::State::Resizing);
            });
            resize.toplevel.send_pending_configure();
            location
        } else {
            let location = self.initial_location + delta;
            data.space.map_element(self.window.clone(), location, false);
            location
        };
        let location_delta = location - self.initial_location;
        let focus = self
            .start_data
            .focus
            .as_ref()
            .map(|(surface, focus_location)| {
                (surface.clone(), *focus_location + location_delta.to_f64())
            });
        handle.motion(data, focus, event);
    }

    fn relative_motion(
        &mut self,
        data: &mut FloworkState,
        handle: &mut PointerInnerHandle<'_, FloworkState>,
        _focus: Option<(WlSurface, Point<f64, Logical>)>,
        event: &RelativeMotionEvent,
    ) {
        handle.relative_motion(data, None, event);
    }

    fn button(
        &mut self,
        data: &mut FloworkState,
        handle: &mut PointerInnerHandle<'_, FloworkState>,
        event: &ButtonEvent,
    ) {
        handle.button(data, event);
        if event.button == self.start_data.button && event.state == BackendButtonState::Released {
            handle.unset_grab(self, data, event.serial, event.time, false);
        }
    }

    fn axis(
        &mut self,
        _data: &mut FloworkState,
        _handle: &mut PointerInnerHandle<'_, FloworkState>,
        _details: AxisFrame,
    ) {
    }

    fn frame(
        &mut self,
        data: &mut FloworkState,
        handle: &mut PointerInnerHandle<'_, FloworkState>,
    ) {
        handle.frame(data);
    }

    fn gesture_swipe_begin(
        &mut self,
        _data: &mut FloworkState,
        _handle: &mut PointerInnerHandle<'_, FloworkState>,
        _event: &smithay::input::pointer::GestureSwipeBeginEvent,
    ) {
    }

    fn gesture_swipe_update(
        &mut self,
        _data: &mut FloworkState,
        _handle: &mut PointerInnerHandle<'_, FloworkState>,
        _event: &smithay::input::pointer::GestureSwipeUpdateEvent,
    ) {
    }

    fn gesture_swipe_end(
        &mut self,
        _data: &mut FloworkState,
        _handle: &mut PointerInnerHandle<'_, FloworkState>,
        _event: &smithay::input::pointer::GestureSwipeEndEvent,
    ) {
    }

    fn gesture_pinch_begin(
        &mut self,
        _data: &mut FloworkState,
        _handle: &mut PointerInnerHandle<'_, FloworkState>,
        _event: &smithay::input::pointer::GesturePinchBeginEvent,
    ) {
    }

    fn gesture_pinch_update(
        &mut self,
        _data: &mut FloworkState,
        _handle: &mut PointerInnerHandle<'_, FloworkState>,
        _event: &smithay::input::pointer::GesturePinchUpdateEvent,
    ) {
    }

    fn gesture_pinch_end(
        &mut self,
        _data: &mut FloworkState,
        _handle: &mut PointerInnerHandle<'_, FloworkState>,
        _event: &smithay::input::pointer::GesturePinchEndEvent,
    ) {
    }

    fn gesture_hold_begin(
        &mut self,
        _data: &mut FloworkState,
        _handle: &mut PointerInnerHandle<'_, FloworkState>,
        _event: &smithay::input::pointer::GestureHoldBeginEvent,
    ) {
    }

    fn gesture_hold_end(
        &mut self,
        _data: &mut FloworkState,
        _handle: &mut PointerInnerHandle<'_, FloworkState>,
        _event: &smithay::input::pointer::GestureHoldEndEvent,
    ) {
    }

    fn start_data(&self) -> &GrabStartData<FloworkState> {
        &self.start_data
    }

    fn unset(&mut self, _data: &mut FloworkState) {
        if let Some(resize) = &self.resize {
            resize.toplevel.with_pending_state(|state| {
                state.states.unset(xdg_toplevel::State::Resizing);
            });
            resize.toplevel.send_pending_configure();
        }
    }
}

impl FloworkState {
    fn initial_window_size(&self) -> Option<Size<i32, Logical>> {
        const MARGIN: i32 = 48;
        const MIN_WINDOW_WIDTH: i32 = 320;
        const MIN_WINDOW_HEIGHT: i32 = 240;

        let output_geometry = self.space.output_geometry(&self.output)?;
        if output_geometry.size.w <= 0 || output_geometry.size.h <= 0 {
            return None;
        }

        let width = (output_geometry.size.w.saturating_sub(MARGIN * 3) / 2).max(MIN_WINDOW_WIDTH);
        let height = output_geometry
            .size
            .h
            .saturating_sub(MARGIN * 2)
            .max(MIN_WINDOW_HEIGHT);
        Some((width, height).into())
    }

    fn initial_shell_window_size(&self) -> Option<Size<i32, Logical>> {
        let size = self.space.output_geometry(&self.output)?.size;
        (size.w > 0 && size.h > 0).then_some(size)
    }

    fn is_shell_window(&self, window: &Window) -> bool {
        let Some(expected_pid) = self.shell_pid.and_then(|pid| i32::try_from(pid).ok()) else {
            return false;
        };
        window
            .wl_surface()
            .and_then(|surface| surface.client())
            .and_then(|client| client.get_credentials(&self.display_handle).ok())
            .is_some_and(|credentials| credentials.pid == expected_pid)
    }

    fn nested_windows(&self) -> Vec<Value> {
        self.space
            .elements()
            .filter(|window| !self.is_shell_window(window))
            .filter_map(|window| {
                let id = self
                    .window_ids
                    .iter()
                    .find(|(_, tracked_window)| tracked_window == window)
                    .map(|(id, _)| *id)?;
                let surface = window.wl_surface()?;
                let (title, app_id) = compositor::with_states(&surface, |states| {
                    let attributes = states
                        .data_map
                        .get::<XdgToplevelSurfaceData>()
                        .expect("xdg_toplevel surface has role attributes")
                        .lock()
                        .expect("xdg_toplevel attributes lock is not poisoned");
                    (attributes.title.clone(), attributes.app_id.clone())
                });
                let app_id = app_id
                    .filter(|value| !value.trim().is_empty())
                    .unwrap_or_else(|| {
                        title
                            .as_deref()
                            .map(str::trim)
                            .filter(|value| !value.is_empty())
                            .unwrap_or("Application")
                            .to_string()
                    });
                let title = title
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .unwrap_or(&app_id);
                let focused = self
                    .seat
                    .get_keyboard()
                    .and_then(|keyboard| keyboard.current_focus())
                    .is_some_and(|focus| focus.id() == surface.id());

                Some(json!({
                    "id": id,
                    "title": title,
                    "app_id": app_id,
                    "is_focused": focused,
                }))
            })
            .collect()
    }

    fn handle_nested_window_action(&mut self, action: &str, raw_id: &str) -> Result<(), String> {
        if raw_id.is_empty() || !raw_id.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err("Invalid nested window id.".to_string());
        }
        let id = raw_id
            .parse::<u64>()
            .map_err(|error| format!("Invalid nested window id: {error}"))?;
        let window = self
            .window_ids
            .iter()
            .find(|(window_id, _)| *window_id == id)
            .map(|(_, window)| window.clone())
            .ok_or_else(|| "Application window is no longer open.".to_string())?;
        let location = self
            .space
            .element_location(&window)
            .ok_or_else(|| "Application window is no longer open.".to_string())?;

        match action {
            "focus" => {
                let surface = window
                    .wl_surface()
                    .map(|surface| surface.into_owned())
                    .ok_or_else(|| "Application surface is no longer open.".to_string())?;
                self.space.map_element(window, location, true);
                let keyboard = self
                    .seat
                    .get_keyboard()
                    .ok_or_else(|| "Nested keyboard is unavailable.".to_string())?;
                keyboard.set_focus(
                    self,
                    Some(surface),
                    smithay::utils::SERIAL_COUNTER.next_serial(),
                );
                Ok(())
            }
            "close" => {
                let toplevel = window
                    .toplevel()
                    .ok_or_else(|| "Application window is no longer open.".to_string())?;
                toplevel.send_close();
                Ok(())
            }
            _ => Err("Unsupported nested window action.".to_string()),
        }
    }

    fn handle_nested_ipc_request(&mut self, request: &str) -> Value {
        let mut fields = request.split('\t');
        let Some(action) = fields.next() else {
            return json!({"ok": false, "error": "Empty nested IPC request."});
        };

        match (action, fields.next(), fields.next()) {
            ("list", None, None) => json!({
                "ok": true,
                "windows": self.nested_windows(),
            }),
            ("focus" | "close", Some(id), None) => {
                match self.handle_nested_window_action(action, id) {
                    Ok(()) => json!({"ok": true}),
                    Err(error) => json!({"ok": false, "error": error}),
                }
            }
            _ => json!({"ok": false, "error": "Invalid nested IPC request."}),
        }
    }

    fn new_window_location(&self) -> Point<i32, Logical> {
        const MARGIN: i32 = 48;
        const MIN_WINDOW_WIDTH: i32 = 320;
        const MIN_WINDOW_HEIGHT: i32 = 240;

        let Some(output_geometry) = self.space.output_geometry(&self.output) else {
            return (MARGIN, MARGIN).into();
        };
        let output_right = output_geometry.loc.x + output_geometry.size.w;
        let output_bottom = output_geometry.loc.y + output_geometry.size.h;
        let fallback_size = self
            .initial_window_size()
            .unwrap_or((MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT).into());
        let windows = self
            .space
            .elements()
            .filter(|window| !self.is_shell_window(window))
            .filter_map(|window| {
                let location = self.space.element_location(window)?;
                let geometry = window.geometry();
                Some(window_placement_geometry(location, geometry, fallback_size))
            })
            .collect::<Vec<_>>();

        let Some(rightmost) = windows
            .iter()
            .max_by_key(|geometry| geometry.loc.x + geometry.size.w)
        else {
            return (
                output_geometry.loc.x + MARGIN,
                output_geometry.loc.y + MARGIN,
            )
                .into();
        };

        let next_x = rightmost.loc.x + rightmost.size.w + MARGIN;
        if next_x + MIN_WINDOW_WIDTH <= output_right {
            return (next_x, rightmost.loc.y).into();
        }

        let next_y = windows
            .iter()
            .map(|geometry| geometry.loc.y + geometry.size.h)
            .max()
            .unwrap_or(output_geometry.loc.y)
            + MARGIN;
        if next_y + MIN_WINDOW_HEIGHT <= output_bottom {
            return (output_geometry.loc.x + MARGIN, next_y).into();
        }

        warn!("No non-overlapping slot for a new toplevel; placing it with a visible offset.");
        let offset = MARGIN * (windows.len() as i32 % 4 + 1);
        (
            output_geometry.loc.x + offset,
            output_geometry.loc.y + offset,
        )
            .into()
    }

    fn remember_input_serial(&mut self, serial: Serial, focus: Option<WlSurface>) {
        if let Some(focus) = focus {
            self.input_serials.push_back((serial, focus));
            if self.input_serials.len() > 128 {
                let _ = self.input_serials.pop_front();
            }
        }
    }

    fn has_input_serial_from_client(&self, serial: Serial, surface: &WlSurface) -> bool {
        self.input_serials
            .iter()
            .rev()
            .find(|(candidate, _)| *candidate == serial)
            .is_some_and(|(_, focus)| focus.same_client_as(&surface.id()))
    }

    fn popup_geometry(
        &self,
        surface: &PopupSurface,
        positioner: PositionerState,
    ) -> Option<Rectangle<i32, Logical>> {
        let popup = PopupKind::Xdg(surface.clone());
        let root_surface = find_popup_root_surface(&popup).ok()?;
        let parent_surface = surface.get_parent_surface()?;
        let window = self
            .space
            .elements()
            .find(|window| window.wl_surface().as_deref() == Some(&root_surface))?;
        let window_location = self.space.element_location(window)?;
        let parent_offset = if parent_surface == root_surface {
            Point::from((0, 0))
        } else {
            let parent_popup = self.popup_manager.find_popup(&parent_surface)?;
            get_popup_toplevel_coords(&parent_popup)
        };
        let parent_geometry_location = window_location + parent_offset;
        let output_geometry = self.space.output_geometry(&self.output)?;
        let output_bounds = Rectangle::new(
            output_geometry.loc - parent_geometry_location,
            output_geometry.size,
        );

        Some(positioner.get_unconstrained_geometry(output_bounds))
    }

    fn surface_under(
        &self,
        location: Point<f64, Logical>,
    ) -> Option<(Window, WlSurface, Point<i32, Logical>)> {
        self.space.elements().rev().find_map(|window| {
            let window_location = self.space.element_location(window)?;
            let render_location = window_location - window.geometry().loc;
            let mut bounding_box = window.bbox_with_popups();
            bounding_box.loc += render_location;
            if !bounding_box.to_f64().contains(location) {
                return None;
            }

            window
                .surface_under(location - render_location.to_f64(), WindowSurfaceType::ALL)
                .map(|(surface, surface_location)| {
                    (window.clone(), surface, surface_location + render_location)
                })
        })
    }

    fn handle_input(&mut self, event: InputEvent<WinitInput>) {
        match event {
            InputEvent::Keyboard { event } => {
                let keyboard = self
                    .seat
                    .get_keyboard()
                    .expect("nested seat keyboard was initialized");
                let serial = smithay::utils::SERIAL_COUNTER.next_serial();
                if event.state() == BackendKeyState::Pressed {
                    self.remember_input_serial(serial, keyboard.current_focus());
                }
                let time = Event::time_msec(&event);
                let _ = keyboard.input(
                    self,
                    event.key_code(),
                    event.state(),
                    serial,
                    time,
                    |_, _, _| FilterResult::Forward::<()>,
                );
            }
            InputEvent::PointerMotionAbsolute { event } => {
                let Some(output_geometry) = self.space.output_geometry(&self.output) else {
                    return;
                };
                let location =
                    event.position_transformed(output_geometry.size) + output_geometry.loc.to_f64();
                let under = self
                    .surface_under(location)
                    .map(|(_, surface, surface_location)| (surface, surface_location.to_f64()));
                let pointer = self.pointer.clone();
                pointer.motion(
                    self,
                    under,
                    &MotionEvent {
                        location,
                        serial: smithay::utils::SERIAL_COUNTER.next_serial(),
                        time: Event::time_msec(&event),
                    },
                );
                pointer.frame(self);
            }
            InputEvent::PointerButton { event } => {
                let serial = smithay::utils::SERIAL_COUNTER.next_serial();
                let pointer = self.pointer.clone();
                let mut keyboard_focus = None;
                if event.state() == BackendButtonState::Pressed {
                    self.remember_input_serial(serial, pointer.current_focus());
                    if let Some((window, _, _)) = self.surface_under(pointer.current_location()) {
                        self.space.raise_element(&window, true);
                        keyboard_focus = window.wl_surface().map(|surface| surface.into_owned());
                    }
                }

                let state = wl_pointer::ButtonState::from(event.state());
                pointer.button(
                    self,
                    &ButtonEvent {
                        button: event.button_code(),
                        state: state
                            .try_into()
                            .expect("valid Wayland pointer button state"),
                        serial,
                        time: Event::time_msec(&event),
                    },
                );
                pointer.frame(self);
                if event.state() == BackendButtonState::Pressed {
                    let keyboard = self
                        .seat
                        .get_keyboard()
                        .expect("nested seat keyboard was initialized");
                    keyboard.set_focus(self, keyboard_focus, serial);
                }
            }
            InputEvent::PointerAxis { event } => {
                let source = event.source();
                let horizontal_v120 = event.amount_v120(Axis::Horizontal);
                let vertical_v120 = event.amount_v120(Axis::Vertical);
                let horizontal = event
                    .amount(Axis::Horizontal)
                    .unwrap_or_else(|| horizontal_v120.unwrap_or(0.0) * 15.0 / 120.0);
                let vertical = event
                    .amount(Axis::Vertical)
                    .unwrap_or_else(|| vertical_v120.unwrap_or(0.0) * 15.0 / 120.0);
                let mut frame = AxisFrame::new(Event::time_msec(&event)).source(source);
                if horizontal != 0.0 {
                    frame = frame
                        .relative_direction(
                            Axis::Horizontal,
                            event.relative_direction(Axis::Horizontal),
                        )
                        .value(Axis::Horizontal, horizontal);
                    if let Some(discrete) = horizontal_v120 {
                        frame = frame.v120(Axis::Horizontal, discrete as i32);
                    }
                }
                if vertical != 0.0 {
                    frame = frame
                        .relative_direction(
                            Axis::Vertical,
                            event.relative_direction(Axis::Vertical),
                        )
                        .value(Axis::Vertical, vertical);
                    if let Some(discrete) = vertical_v120 {
                        frame = frame.v120(Axis::Vertical, discrete as i32);
                    }
                }
                if event.source() == AxisSource::Finger {
                    if event.amount(Axis::Horizontal) == Some(0.0) {
                        frame = frame.stop(Axis::Horizontal);
                    }
                    if event.amount(Axis::Vertical) == Some(0.0) {
                        frame = frame.stop(Axis::Vertical);
                    }
                }
                let pointer = self.pointer.clone();
                pointer.axis(self, frame);
                pointer.frame(self);
            }
            _ => {}
        }
    }
}

impl BufferHandler for FloworkState {
    fn buffer_destroyed(&mut self, _buffer: &WlBuffer) {}
}

impl DmabufHandler for FloworkState {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.dmabuf_state
    }

    fn dmabuf_imported(
        &mut self,
        _global: &DmabufGlobal,
        dmabuf: Dmabuf,
        notifier: ImportNotifier,
    ) {
        match self.backend.renderer().import_dmabuf(&dmabuf, None) {
            Ok(_) => {
                if let Err(error) = notifier.successful::<Self>() {
                    warn!("Could not confirm dmabuf import: {error}");
                }
            }
            Err(error) => {
                warn!("Could not import dmabuf: {error}");
                notifier.failed();
            }
        }
    }
}

impl CompositorHandler for FloworkState {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client
            .get_data::<WaylandClientState>()
            .expect("client was not initialized with WaylandClientState")
            .compositor_state
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        self.popup_manager.commit(surface);

        if let Some(window) = self
            .space
            .elements()
            .find(|window| window.wl_surface().as_deref() == Some(surface))
            .cloned()
        {
            window.on_commit();
            if let Some(toplevel) = window.toplevel() {
                if !toplevel.is_initial_configure_sent() {
                    if !self.is_shell_window(&window) {
                        let (min_size, max_size) = toplevel_size_hints(surface);
                        toplevel.with_pending_state(|state| {
                            if let Some(size) = state.size {
                                state.size = Some(constrain_window_size(
                                    (size.w, size.h),
                                    min_size,
                                    max_size,
                                ));
                            }
                        });
                    }
                    toplevel.send_configure();
                }
            }
        }
    }
}

impl OutputHandler for FloworkState {}

impl ShmHandler for FloworkState {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

impl SeatHandler for FloworkState {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seat_state
    }

    fn focus_changed(&mut self, _seat: &Seat<Self>, _focused: Option<&WlSurface>) {}
}

impl XdgShellHandler for FloworkState {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        let window = Window::new_wayland_window(surface);
        let is_shell_window = self.is_shell_window(&window);
        if !is_shell_window {
            let id = self.next_window_id;
            self.next_window_id = self.next_window_id.saturating_add(1);
            self.window_ids.push((id, window.clone()));
        }
        let initial_size = if is_shell_window {
            self.initial_shell_window_size()
        } else {
            self.initial_window_size()
        };
        if let (Some(toplevel), Some(size)) = (window.toplevel(), initial_size) {
            toplevel.with_pending_state(|state| {
                state.size = Some(size);
                if is_shell_window {
                    state.states.set(xdg_toplevel::State::Fullscreen);
                }
            });
            info!("Requesting initial xdg_toplevel size {}x{}", size.w, size.h);
        }
        let focus_surface = window.wl_surface().map(|surface| surface.into_owned());
        let location = if is_shell_window {
            self.space
                .output_geometry(&self.output)
                .map(|geometry| geometry.loc)
                .unwrap_or_default()
        } else {
            self.new_window_location()
        };
        if is_shell_window {
            info!(
                "Mapping shell xdg_toplevel at {},{}",
                location.x, location.y
            );
        } else {
            info!("Mapping xdg_toplevel at {},{}", location.x, location.y);
        }
        self.space.map_element(window, location, true);
        if let Some(surface) = focus_surface {
            let keyboard = self
                .seat
                .get_keyboard()
                .expect("nested seat keyboard was initialized");
            keyboard.set_focus(
                self,
                Some(surface),
                smithay::utils::SERIAL_COUNTER.next_serial(),
            );
        }
    }

    fn new_popup(&mut self, surface: PopupSurface, positioner: PositionerState) {
        if let Err(error) = self
            .popup_manager
            .track_popup(PopupKind::Xdg(surface.clone()))
        {
            warn!("Could not track xdg_popup: {error}");
            surface.send_popup_done();
            return;
        }

        let geometry = self
            .popup_geometry(&surface, positioner)
            .unwrap_or_else(|| {
                warn!("Could not constrain xdg_popup to its output; using the requested geometry.");
                positioner.get_geometry()
            });
        surface.with_pending_state(|state| state.geometry = geometry);
        if let Err(error) = surface.send_configure() {
            warn!("Could not configure xdg_popup: {error}");
            surface.send_popup_done();
        }
    }

    fn reposition_request(
        &mut self,
        surface: PopupSurface,
        positioner: PositionerState,
        token: u32,
    ) {
        let geometry = self
            .popup_geometry(&surface, positioner)
            .unwrap_or_else(|| {
                warn!("Could not constrain repositioned xdg_popup; using the requested geometry.");
                positioner.get_geometry()
            });
        surface.with_pending_state(|state| state.geometry = geometry);
        surface.send_repositioned(token);
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        let wl_surface = surface.wl_surface().clone();
        let window = self
            .space
            .elements()
            .find(|window| window.wl_surface().as_deref() == Some(&wl_surface))
            .cloned();
        self.window_ids.retain(|(_, tracked_window)| {
            tracked_window.wl_surface().as_deref() != Some(&wl_surface)
        });
        if let Some(window) = window {
            self.space.unmap_elem(&window);
            info!("Unmapped destroyed xdg_toplevel");
        }

        let keyboard = self
            .seat
            .get_keyboard()
            .expect("nested seat keyboard was initialized");
        if keyboard
            .current_focus()
            .is_some_and(|focus| focus.same_client_as(&wl_surface.id()))
        {
            let focus = self
                .space
                .elements()
                .rev()
                .find_map(|window| window.wl_surface().map(|surface| surface.into_owned()));
            keyboard.set_focus(self, focus, smithay::utils::SERIAL_COUNTER.next_serial());
        }
    }

    fn resize_request(
        &mut self,
        surface: ToplevelSurface,
        _seat: smithay::reexports::wayland_server::protocol::wl_seat::WlSeat,
        serial: Serial,
        edges: xdg_toplevel::ResizeEdge,
    ) {
        if matches!(edges, xdg_toplevel::ResizeEdge::None) {
            warn!("Ignoring toplevel resize request without a resize edge.");
            return;
        }
        if !self.pointer.has_grab(serial) {
            warn!("Ignoring toplevel resize request with an invalid pointer serial.");
            return;
        }

        let Some(start_data) = self.pointer.grab_start_data() else {
            warn!("Ignoring toplevel resize request without pointer grab start data.");
            return;
        };
        let Some((focus, _)) = start_data.focus.as_ref() else {
            warn!("Ignoring toplevel resize request without pointer focus.");
            return;
        };
        if !focus.same_client_as(&surface.wl_surface().id()) {
            warn!("Ignoring toplevel resize request from a client without pointer focus.");
            return;
        }

        let Some(window) = self
            .space
            .elements()
            .find(|window| window.wl_surface().as_deref() == Some(surface.wl_surface()))
            .cloned()
        else {
            warn!("Ignoring toplevel resize request for an unmapped window.");
            return;
        };
        let Some(initial_location) = self.space.element_location(&window) else {
            warn!("Ignoring toplevel resize request for a window outside the desktop space.");
            return;
        };
        let initial_size = window.geometry().size;
        if initial_size.w <= 0 || initial_size.h <= 0 {
            warn!("Ignoring toplevel resize request for a window without a committed size.");
            return;
        }
        let (min_size, max_size) = toplevel_size_hints(surface.wl_surface());

        info!(
            "Starting xdg_toplevel resize from {}x{} at {edges:?}",
            initial_size.w, initial_size.h
        );
        let pointer = self.pointer.clone();
        pointer.set_grab(
            self,
            WindowInteractiveGrab {
                start_data,
                window,
                initial_location,
                resize: Some(WindowResize {
                    toplevel: surface,
                    edges,
                    initial_size,
                    min_size,
                    max_size,
                }),
            },
            serial,
            Focus::Keep,
        );
    }

    fn move_request(
        &mut self,
        surface: ToplevelSurface,
        _seat: smithay::reexports::wayland_server::protocol::wl_seat::WlSeat,
        serial: smithay::utils::Serial,
    ) {
        if !self.pointer.has_grab(serial) {
            warn!("Ignoring toplevel move request with an invalid pointer serial.");
            return;
        }

        let Some(start_data) = self.pointer.grab_start_data() else {
            warn!("Ignoring toplevel move request without pointer grab start data.");
            return;
        };
        let Some((focus, _)) = start_data.focus.as_ref() else {
            warn!("Ignoring toplevel move request without pointer focus.");
            return;
        };
        if !focus.same_client_as(&surface.wl_surface().id()) {
            warn!("Ignoring toplevel move request from a client without pointer focus.");
            return;
        }

        let Some(window) = self
            .space
            .elements()
            .find(|window| window.wl_surface().as_deref() == Some(surface.wl_surface()))
            .cloned()
        else {
            warn!("Ignoring toplevel move request for an unmapped window.");
            return;
        };
        let Some(initial_location) = self.space.element_location(&window) else {
            warn!("Ignoring toplevel move request for a window outside the desktop space.");
            return;
        };

        let pointer = self.pointer.clone();
        pointer.set_grab(
            self,
            WindowInteractiveGrab {
                start_data,
                window,
                initial_location,
                resize: None,
            },
            serial,
            Focus::Keep,
        );
    }

    fn grab(
        &mut self,
        surface: PopupSurface,
        _seat: smithay::reexports::wayland_server::protocol::wl_seat::WlSeat,
        serial: Serial,
    ) {
        let popup = PopupKind::Xdg(surface);
        let root_surface = match find_popup_root_surface(&popup) {
            Ok(surface) => surface,
            Err(error) => {
                warn!("Ignoring xdg_popup grab with no live root surface: {error}");
                return;
            }
        };
        if !self.has_input_serial_from_client(serial, &root_surface) {
            warn!("Ignoring xdg_popup grab with an invalid or unrelated input serial.");
            return;
        }

        let popup_grab =
            match self
                .popup_manager
                .grab_popup(root_surface, popup, &self.seat, serial)
            {
                Ok(grab) => grab,
                Err(error) => {
                    warn!("Could not grab xdg_popup: {error}");
                    return;
                }
            };

        let keyboard = self
            .seat
            .get_keyboard()
            .expect("nested seat keyboard was initialized");
        keyboard.set_grab(self, PopupKeyboardGrab::new(&popup_grab), serial);
        if let Some(focus) = popup_grab.current_grab() {
            keyboard.set_focus(self, Some(focus), serial);
        }

        let pointer = self.pointer.clone();
        pointer.set_grab(
            self,
            PopupPointerGrab::new(&popup_grab),
            serial,
            Focus::Keep,
        );
    }
}

delegate_compositor!(FloworkState);
smithay::delegate_dmabuf!(FloworkState);
delegate_output!(FloworkState);
delegate_seat!(FloworkState);
delegate_shm!(FloworkState);
delegate_xdg_shell!(FloworkState);

fn main() -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt().with_target(false).init();

    let mut event_loop = EventLoop::<FloworkState>::try_new()?;
    let display = Display::<FloworkState>::new()?;
    let display_handle = display.handle();
    let loop_handle = event_loop.handle();

    let socket = smithay::wayland::socket::ListeningSocketSource::new_auto()?;
    let socket_name = socket.socket_name().to_string_lossy().into_owned();
    loop_handle.insert_source(socket, |stream, _, state| {
        if let Err(error) = state
            .display_handle
            .insert_client(stream, Arc::new(WaylandClientState::default()))
        {
            warn!("Could not accept Wayland client: {error}");
        }
    })?;
    loop_handle.insert_source(
        Generic::new(display, Interest::READ, CalloopMode::Level),
        |_, display, state| {
            let dispatch_result = unsafe { display.get_mut().dispatch_clients(state) };
            dispatch_result.map_err(io::Error::other)?;
            Ok(PostAction::Continue)
        },
    )?;

    let attributes = WindowAttributes::default()
        .with_title("Flowork Smithay - Nested Compositor")
        .with_inner_size(LogicalSize::new(1280.0, 720.0))
        .with_resizable(true);
    let (mut backend, mut window_events) = winit::init_from_attributes::<GlesRenderer>(attributes)?;
    backend.renderer().bind_wl_display(&display_handle)?;
    let mode = Mode {
        size: backend.window_size(),
        refresh: 60_000,
    };
    let output = Output::new(
        "flowork-nested".into(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: "Flowork".into(),
            model: "Nested".into(),
        },
    );
    output.create_global::<FloworkState>(&display_handle);
    output.change_current_state(
        Some(mode),
        Some(Transform::Flipped180),
        None,
        Some((0, 0).into()),
    );
    output.set_preferred(mode);

    let compositor_state = CompositorState::new::<FloworkState>(&display_handle);
    let mut shm_state = ShmState::new::<FloworkState>(&display_handle, vec![]);
    shm_state.update_formats(backend.renderer().shm_formats());
    let mut dmabuf_state = DmabufState::new();
    let dmabuf_global = dmabuf_state
        .create_global::<FloworkState>(&display_handle, backend.renderer().dmabuf_formats());
    let xdg_shell_state = XdgShellState::new::<FloworkState>(&display_handle);
    let output_manager_state =
        OutputManagerState::new_with_xdg_output::<FloworkState>(&display_handle);
    let mut seat_state = SeatState::new();
    let mut seat = seat_state.new_wl_seat(&display_handle, "flowork-nested");
    let pointer = seat.add_pointer();
    seat.add_keyboard(XkbConfig::default(), 200, 25)?;
    let mut space = Space::default();
    space.map_output(&output, (0, 0));
    let damage_tracker = OutputDamageTracker::from_output(&output);
    let shell_executable = std::env::var_os("FLOWORK_SHELL_EXECUTABLE");
    let mut _ipc_socket_cleanup = None;
    let ipc_socket_path = if shell_executable.is_some() {
        let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .ok_or("XDG_RUNTIME_DIR is required for nested shell IPC")?;
        let path = runtime_dir.join(format!("flowork-nested-{}.sock", std::process::id()));
        let listener = UnixListener::bind(&path)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        _ipc_socket_cleanup = Some(SocketPathCleanup(path.clone()));
        loop_handle.insert_source(
            Generic::new(listener, Interest::READ, CalloopMode::Level),
            |_, listener, state| loop {
                let (mut stream, _) = match listener.accept() {
                    Ok(connection) => connection,
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        break Ok(PostAction::Continue)
                    }
                    Err(error) => {
                        warn!("Could not accept nested shell IPC client: {error}");
                        break Ok(PostAction::Continue);
                    }
                };
                let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
                let _ = stream.set_write_timeout(Some(Duration::from_millis(100)));
                let response = match stream.try_clone() {
                    Ok(reader_stream) => {
                        let mut request = String::new();
                        match BufReader::new(reader_stream)
                            .take(4096)
                            .read_line(&mut request)
                        {
                            Ok(0) => json!({
                                "ok": false,
                                "error": "Empty nested IPC request.",
                            }),
                            Ok(_) => state
                                .handle_nested_ipc_request(request.trim_end_matches(['\r', '\n'])),
                            Err(error) => {
                                warn!("Could not read nested shell IPC request: {error}");
                                json!({
                                    "ok": false,
                                    "error": "Could not read nested IPC request.",
                                })
                            }
                        }
                    }
                    Err(error) => {
                        warn!("Could not prepare nested shell IPC response: {error}");
                        continue;
                    }
                };
                match serde_json::to_vec(&response) {
                    Ok(mut bytes) => {
                        bytes.push(b'\n');
                        if let Err(error) = stream.write_all(&bytes) {
                            warn!("Could not write nested shell IPC response: {error}");
                        }
                    }
                    Err(error) => warn!("Could not encode nested shell IPC response: {error}"),
                }
            },
        )?;
        Some(path)
    } else {
        None
    };
    let mut shell_child = if let Some(executable) = shell_executable {
        let mut command = Command::new(&executable);
        command
            .env("WAYLAND_DISPLAY", &socket_name)
            .env("FLOWORK_NESTED_SHELL", "1")
            .env_remove("NIRI_SOCKET");
        if let Some(path) = &ipc_socket_path {
            command.env("FLOWORK_NESTED_IPC_SOCKET", path);
        }
        let child = command.spawn()?;
        info!("Started nested shell client pid={}", child.id());
        Some(child)
    } else {
        None
    };

    let mut state = FloworkState {
        display_handle: display_handle.clone(),
        backend,
        compositor_state,
        shm_state,
        xdg_shell_state,
        dmabuf_state,
        _dmabuf_global: dmabuf_global,
        _output_manager_state: output_manager_state,
        seat_state,
        seat,
        pointer,
        popup_manager: PopupManager::default(),
        input_serials: VecDeque::new(),
        output,
        space,
        damage_tracker,
        shell_pid: shell_child.as_ref().map(|child| child.id()),
        window_ids: Vec::new(),
        next_window_id: 1,
    };

    info!("Nested Wayland socket ready: {socket_name}");
    info!("Connect a client with WAYLAND_DISPLAY={socket_name}; close the window to exit.");

    let mut running = true;
    let start_time = Instant::now();
    while running {
        let status = window_events.dispatch_new_events(|event| match event {
            WinitEvent::CloseRequested => running = false,
            WinitEvent::Input(event) => state.handle_input(event),
            WinitEvent::Resized { size, .. } => {
                let mode = Mode {
                    size,
                    refresh: 60_000,
                };
                state
                    .output
                    .change_current_state(Some(mode), None, None, None);
                state.output.set_preferred(mode);
                state.space.map_output(&state.output, (0, 0));
            }
            _ => {}
        });

        if !running || matches!(status, PumpStatus::Exit(_)) {
            break;
        }

        state.space.refresh();
        state.popup_manager.cleanup();
        // Avoid NVIDIA's failing buffer-age query; age zero forces a full repaint.
        let age = 0;
        let (renderer, mut framebuffer) = state.backend.bind()?;
        let elements =
            space_render_elements::<_, Window, _>(renderer, [&state.space], &state.output, 1.0)?;
        let result = state.damage_tracker.render_output(
            renderer,
            &mut framebuffer,
            age,
            &elements,
            [0.055, 0.075, 0.105, 1.0],
        )?;
        drop(framebuffer);
        if let Some(damage) = result.damage {
            state.backend.submit(Some(damage))?;
        }

        let output = state.output.clone();
        let frame_time = start_time.elapsed();
        for window in state.space.elements() {
            window.send_frame(
                &output,
                frame_time,
                Some(Duration::from_millis(16)),
                |_, _| Some(output.clone()),
            );
        }

        event_loop.dispatch(Some(Duration::from_millis(4)), &mut state)?;
        state.display_handle.flush_clients()?;
        thread::sleep(Duration::from_millis(12));
    }

    if let Some(child) = shell_child.as_mut() {
        if child.try_wait()?.is_none() {
            child.kill()?;
        }
        let _ = child.wait()?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resizing_top_left_keeps_the_opposite_corner_fixed() {
        let initial_location = (100, 120).into();
        let initial_size = (400, 300).into();
        let (location, size) = resized_window_geometry(
            initial_location,
            initial_size,
            (50, 25).into(),
            xdg_toplevel::ResizeEdge::TopLeft,
            (0, 0).into(),
            (0, 0).into(),
        );

        assert_eq!(location, (150, 145).into());
        assert_eq!(size, (350, 275).into());
        assert_eq!(location.x + size.w, initial_location.x + initial_size.w);
        assert_eq!(location.y + size.h, initial_location.y + initial_size.h);
    }

    #[test]
    fn resizing_clamps_to_the_minimum_without_moving_the_fixed_edge() {
        let initial_location = (100, 120).into();
        let initial_size = (300, 240).into();
        let (location, size) = resized_window_geometry(
            initial_location,
            initial_size,
            (500, 0).into(),
            xdg_toplevel::ResizeEdge::Left,
            (0, 0).into(),
            (0, 0).into(),
        );

        assert_eq!(size.w, 64);
        assert_eq!(location.x + size.w, initial_location.x + initial_size.w);
    }

    #[test]
    fn resizing_respects_client_min_and_max_hints_per_axis() {
        let initial_location = (100, 120).into();
        let initial_size = (150, 120).into();
        let min_size = (180, 90).into();
        let max_size = (220, 170).into();

        let (min_location, min_clamped_size) = resized_window_geometry(
            initial_location,
            initial_size,
            (100, 100).into(),
            xdg_toplevel::ResizeEdge::TopLeft,
            min_size,
            max_size,
        );
        assert_eq!(min_clamped_size, (180, 90).into());
        assert_eq!(
            min_location.x + min_clamped_size.w,
            initial_location.x + initial_size.w
        );
        assert_eq!(
            min_location.y + min_clamped_size.h,
            initial_location.y + initial_size.h
        );

        let (max_location, max_clamped_size) = resized_window_geometry(
            initial_location,
            initial_size,
            (-200, -200).into(),
            xdg_toplevel::ResizeEdge::TopLeft,
            min_size,
            max_size,
        );
        assert_eq!(max_clamped_size, (220, 170).into());
        assert_eq!(
            max_location.x + max_clamped_size.w,
            initial_location.x + initial_size.w
        );
        assert_eq!(
            max_location.y + max_clamped_size.h,
            initial_location.y + initial_size.h
        );
        assert_eq!(
            constrain_window_size((1012, 757), min_size, max_size),
            (220, 170).into()
        );
    }

    #[test]
    fn initial_window_size_respects_client_max_hints() {
        assert_eq!(
            constrain_window_size((1012, 757), (320, 240).into(), (1200, 650).into()),
            (1012, 650).into()
        );
    }

    #[test]
    fn uncommitted_toplevels_reserve_their_initial_slot() {
        let location = (48, 48).into();
        let geometry = Rectangle::new((0, 0).into(), (0, 0).into());

        assert_eq!(
            window_placement_geometry(location, geometry, (1012, 758).into()),
            Rectangle::new(location, (1012, 758).into())
        );
    }
}
