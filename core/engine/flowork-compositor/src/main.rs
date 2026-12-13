use std::{
    collections::VecDeque,
    error::Error,
    io,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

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
        wayland_server::{
            backend::{ClientData, ClientId, DisconnectReason},
            protocol::{wl_buffer::WlBuffer, wl_pointer, wl_surface::WlSurface},
            Client, Display, DisplayHandle, Resource,
        },
        winit::{dpi::LogicalSize, platform::pump_events::PumpStatus, window::WindowAttributes},
    },
    utils::{Logical, Point, Rectangle, Serial, Transform},
    wayland::{
        buffer::BufferHandler,
        compositor::{CompositorClientState, CompositorHandler, CompositorState},
        dmabuf::{DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier},
        output::{OutputHandler, OutputManagerState},
        seat::WaylandFocus,
        shell::xdg::{
            PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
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
}

struct WindowMoveGrab {
    start_data: GrabStartData<FloworkState>,
    window: Window,
    initial_location: Point<i32, Logical>,
}

impl PointerGrab<FloworkState> for WindowMoveGrab {
    fn motion(
        &mut self,
        data: &mut FloworkState,
        handle: &mut PointerInnerHandle<'_, FloworkState>,
        _focus: Option<(WlSurface, Point<f64, Logical>)>,
        event: &MotionEvent,
    ) {
        let delta = (event.location - self.start_data.location).to_i32_round();
        data.space
            .map_element(self.window.clone(), self.initial_location + delta, false);
        let focus = self
            .start_data
            .focus
            .as_ref()
            .map(|(surface, location)| (surface.clone(), *location + delta.to_f64()));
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

    fn unset(&mut self, _data: &mut FloworkState) {}
}

impl FloworkState {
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
        let focus_surface = window.wl_surface().map(|surface| surface.into_owned());
        self.space.map_element(window, (48, 48), true);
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
            WindowMoveGrab {
                start_data,
                window,
                initial_location,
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
        let age = state.backend.buffer_age().unwrap_or(0);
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

    Ok(())
}
