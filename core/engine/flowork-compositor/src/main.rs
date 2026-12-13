use std::{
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
            InputEvent, KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent,
        },
        renderer::{
            damage::OutputDamageTracker, gles::GlesRenderer, utils::on_commit_buffer_handler,
            ImportDma, ImportEgl, ImportMemWl,
        },
        winit::{self, WinitEvent, WinitGraphicsBackend, WinitInput},
    },
    delegate_compositor, delegate_output, delegate_seat, delegate_shm, delegate_xdg_shell,
    desktop::{
        space::{space_render_elements, Space},
        Window, WindowSurfaceType,
    },
    input::{
        keyboard::{FilterResult, XkbConfig},
        pointer::{AxisFrame, ButtonEvent, MotionEvent, PointerHandle},
        Seat, SeatHandler, SeatState,
    },
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::{
        calloop::{generic::Generic, EventLoop, Interest, Mode as CalloopMode, PostAction},
        wayland_server::{
            backend::{ClientData, ClientId, DisconnectReason},
            protocol::{wl_buffer::WlBuffer, wl_pointer, wl_surface::WlSurface},
            Client, Display, DisplayHandle,
        },
        winit::{dpi::LogicalSize, platform::pump_events::PumpStatus, window::WindowAttributes},
    },
    utils::Transform,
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
    output: Output,
    space: Space<Window>,
    damage_tracker: OutputDamageTracker,
}

impl FloworkState {
    fn handle_input(&mut self, event: InputEvent<WinitInput>) {
        match event {
            InputEvent::Keyboard { event } => {
                let keyboard = self
                    .seat
                    .get_keyboard()
                    .expect("nested seat keyboard was initialized");
                let serial = smithay::utils::SERIAL_COUNTER.next_serial();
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
                    .space
                    .element_under(location)
                    .and_then(|(window, window_loc)| {
                        window
                            .surface_under(location - window_loc.to_f64(), WindowSurfaceType::ALL)
                            .map(|(surface, surface_loc)| {
                                (surface, surface_loc.to_f64() + window_loc.to_f64())
                            })
                    });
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
                if event.state() == BackendButtonState::Pressed {
                    let window = self
                        .space
                        .element_under(pointer.current_location())
                        .map(|(window, _)| window.clone());
                    if let Some(window) = window {
                        self.space.raise_element(&window, true);
                        if let Some(surface) =
                            window.wl_surface().map(|surface| surface.into_owned())
                        {
                            let keyboard = self
                                .seat
                                .get_keyboard()
                                .expect("nested seat keyboard was initialized");
                            keyboard.set_focus(self, Some(surface), serial);
                        }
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

    fn new_popup(&mut self, surface: PopupSurface, _positioner: PositionerState) {
        warn!("Popup surfaces are not supported in this initial prototype; dismissing popup.");
        surface.send_popup_done();
    }

    fn reposition_request(
        &mut self,
        surface: PopupSurface,
        _positioner: PositionerState,
        token: u32,
    ) {
        surface.send_repositioned(token);
    }

    fn grab(
        &mut self,
        _surface: PopupSurface,
        _seat: smithay::reexports::wayland_server::protocol::wl_seat::WlSeat,
        _serial: smithay::utils::Serial,
    ) {
        warn!("Popup grabs are unavailable until nested input is implemented.");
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
