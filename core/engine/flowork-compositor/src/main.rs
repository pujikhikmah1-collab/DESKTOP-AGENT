use std::{
    collections::VecDeque,
    error::Error,
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::{fs::PermissionsExt, io::OwnedFd, net::UnixListener},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use serde_json::{json, Value};
#[cfg(feature = "drm")]
use signal_hook::{
    consts::signal::{SIGINT, SIGTERM},
    flag as signal_flag,
};
use smithay::{
    backend::{
        allocator::dmabuf::Dmabuf,
        input::{
            AbsolutePositionEvent, Axis, AxisSource, ButtonState as BackendButtonState, Event,
            InputBackend, InputEvent, KeyState as BackendKeyState, KeyboardKeyEvent,
            PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
        },
        renderer::{
            damage::OutputDamageTracker, gles::GlesRenderer, utils::on_commit_buffer_handler,
            ImportDma, ImportEgl, ImportMemWl,
        },
        winit::{self, WinitEvent, WinitGraphicsBackend},
    },
    delegate_compositor, delegate_output, delegate_seat, delegate_shm, delegate_xdg_shell,
    desktop::{
        find_popup_root_surface, get_popup_toplevel_coords,
        space::{space_render_elements, Space},
        PopupKeyboardGrab, PopupKind, PopupManager, PopupPointerGrab, Window, WindowSurfaceType,
    },
    input::{
        keyboard::{keysyms, FilterResult, Keysym, XkbConfig},
        pointer::{
            AxisFrame, ButtonEvent, CursorImageStatus, Focus, GrabStartData, MotionEvent,
            PointerGrab, PointerHandle, PointerInnerHandle, RelativeMotionEvent,
        },
        Seat, SeatHandler, SeatState,
    },
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::{
        calloop::{
            generic::Generic, EventLoop, Interest, LoopHandle, Mode as CalloopMode, PostAction,
        },
        wayland_protocols::xdg::shell::server::xdg_toplevel,
        wayland_server::{
            backend::{ClientData, ClientId, DisconnectReason},
            protocol::{wl_buffer::WlBuffer, wl_pointer, wl_surface::WlSurface},
            Client, Display, DisplayHandle, Resource,
        },
        winit::{dpi::LogicalSize, platform::pump_events::PumpStatus, window::WindowAttributes},
    },
    utils::{Logical, Point, Rectangle, Serial, Size, Transform},
    wayland::selection::SelectionTarget,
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
        xwayland_shell::{XWaylandShellHandler, XWaylandShellState},
    },
    xwayland::{
        xwm::{Reorder, ResizeEdge, XwmId},
        X11Surface, X11Wm, XWayland, XWaylandClientData, XWaylandEvent, XwmHandler,
    },
};
use tracing::{info, warn};

const TOP_PANEL_HEIGHT: i32 = 50;

#[cfg(feature = "drm")]
use smithay::{
    backend::{
        allocator::{
            gbm::{GbmAllocator, GbmBufferFlags, GbmDevice},
            Format as DrmFormat, Fourcc,
        },
        drm::{
            compositor::{FrameFlags, PrimaryPlaneElement},
            exporter::gbm::GbmFramebufferExporter,
            output::{DrmOutput, DrmOutputManager, DrmOutputRenderElements},
            DrmDevice, DrmDeviceFd, DrmDeviceNotifier, DrmEvent,
        },
        egl::{context::EGLContext, EGLDisplay},
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        session::{
            libseat::{LibSeatSession, LibSeatSessionNotifier},
            Event as SessionEvent, Session,
        },
        udev::{all_gpus, primary_gpu},
    },
    reexports::{
        drm::control::{connector, Device as DrmControlDevice, ModeTypeFlags},
        input::Libinput,
    },
    utils::DeviceFd,
};

#[cfg(feature = "drm")]
use smithay::desktop::space::SpaceRenderElements;
#[cfg(feature = "drm")]
use smithay::{
    backend::renderer::element::{
        solid::{SolidColorBuffer, SolidColorRenderElement},
        surface::{render_elements_from_surface_tree, WaylandSurfaceRenderElement},
        Kind,
    },
    input::pointer::CursorImageSurfaceData,
};
#[cfg(feature = "drm")]
use std::io::IsTerminal;
#[cfg(feature = "drm")]
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(feature = "drm")]
smithay::backend::renderer::element::render_elements! {
    DrmRenderElement<=GlesRenderer>;
    Space=SpaceRenderElements<GlesRenderer, WaylandSurfaceRenderElement<GlesRenderer>>,
    CursorSurface=WaylandSurfaceRenderElement<GlesRenderer>,
    CursorShape=SolidColorRenderElement,
}

#[derive(Clone, Copy)]
enum DrmLaunchMode {
    BoundedTest,
    LoginSession,
}

fn process_matches_login_session(
    session_type: &str,
    process_session: u32,
    login_leader: u32,
    process_id: u32,
) -> bool {
    match session_type {
        "tty" => process_session == login_leader,
        "wayland" => process_session == process_id,
        _ => false,
    }
}

#[cfg(feature = "drm")]
fn require_dedicated_tty(mode: DrmLaunchMode) -> Result<(), Box<dyn Error>> {
    if smithay::reexports::rustix::process::geteuid().is_root() {
        return Err("The DRM backend must not be run as root.".into());
    }
    let active_terminal = fs::read_to_string("/sys/class/tty/tty0/active")?;

    match mode {
        DrmLaunchMode::BoundedTest => {
            const TEST_TTY: &str = "tty3";
            if !io::stdin().is_terminal() {
                return Err(
                    format!("DRM test requires an interactive {TEST_TTY} terminal.").into(),
                );
            }
            let terminal = fs::read_link("/proc/self/fd/0")?;
            let terminal_name = terminal
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or("Could not identify the terminal attached to stdin.")?;
            if terminal_name != TEST_TTY || active_terminal.trim() != TEST_TTY {
                return Err(format!(
                    "DRM test is restricted to active /dev/{TEST_TTY}; stdin is attached to {terminal_name} and the active VT is {}.",
                    active_terminal.trim()
                )
                .into());
            }
        }
        DrmLaunchMode::LoginSession => {
            const SESSION_TTY: &str = "tty1";
            let session_type = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
            if std::env::var("XDG_VTNR").as_deref() != Ok("1")
                || !matches!(session_type.as_str(), "tty" | "wayland")
                || active_terminal.trim() != SESSION_TTY
            {
                return Err(
                    "Persistent DRM mode requires the active local login session on tty1.".into(),
                );
            }

            let terminal = fs::read_link("/proc/self/fd/0")?;
            let terminal_name = terminal
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or("Could not identify the login terminal attached to stdin.")?;
            if terminal_name != SESSION_TTY || !io::stdin().is_terminal() {
                return Err(
                    "Persistent DRM mode must be launched directly by the tty1 login session."
                        .into(),
                );
            }

            let process_stat = fs::read_to_string("/proc/self/stat")?;
            let (_, process_fields) = process_stat
                .rsplit_once(')')
                .ok_or("Could not identify the login-session process.")?;
            let process_fields = process_fields.split_whitespace().collect::<Vec<_>>();
            let process_id = std::process::id();
            let process_session = process_fields
                .get(3)
                .ok_or("Could not identify the login-session ID.")?
                .parse::<u32>()?;

            let session_id = std::env::var("XDG_SESSION_ID")?;
            if session_id.is_empty() || !session_id.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err("The active logind session ID is missing or invalid.".into());
            }
            let session = Command::new("loginctl")
                .arg("show-session")
                .arg(&session_id)
                .arg("--no-pager")
                .args([
                    "-p", "User", "-p", "Seat", "-p", "VTNr", "-p", "TTY", "-p", "Type", "-p",
                    "Class", "-p", "Remote", "-p", "Active", "-p", "Leader",
                ])
                .output()?;
            if !session.status.success() {
                return Err("Could not verify the active logind session.".into());
            }
            let properties = String::from_utf8(session.stdout)?;
            let session_leader = properties
                .lines()
                .find_map(|line| line.strip_prefix("Leader="))
                .ok_or("Could not identify the active logind session leader.")?
                .parse::<u32>()?;
            if !process_matches_login_session(
                &session_type,
                process_session,
                session_leader,
                process_id,
            ) {
                return Err(
                    "Persistent DRM mode cannot be launched from a terminal inside another desktop."
                        .into(),
                );
            }
            let required_properties = [
                format!(
                    "User={}",
                    smithay::reexports::rustix::process::geteuid().as_raw()
                ),
                "Seat=seat0".to_owned(),
                "VTNr=1".to_owned(),
                "TTY=tty1".to_owned(),
                format!("Type={session_type}"),
                "Class=user".to_owned(),
                "Remote=no".to_owned(),
                "Active=yes".to_owned(),
            ];
            if required_properties
                .iter()
                .any(|property| !properties.lines().any(|line| line == property))
            {
                return Err(
                    "Persistent DRM mode requires the active local user login on tty1.".into(),
                );
            }
        }
    }
    Ok(())
}

#[cfg(feature = "drm")]
fn find_connected_output(
    device: &DrmDevice,
) -> Result<
    (
        connector::Info,
        smithay::reexports::drm::control::crtc::Handle,
        smithay::reexports::drm::control::Mode,
    ),
    Box<dyn Error>,
> {
    let resources = device.resource_handles()?;
    for handle in resources.connectors() {
        let connector = match device.get_connector(*handle, true) {
            Ok(connector) => connector,
            Err(error) => {
                warn!("Could not inspect DRM connector {handle:?}: {error}");
                continue;
            }
        };
        if connector.state() != connector::State::Connected {
            continue;
        }

        let mode = connector
            .modes()
            .iter()
            .find(|mode| mode.mode_type().contains(ModeTypeFlags::PREFERRED))
            .or_else(|| connector.modes().first())
            .copied();
        let Some(mode) = mode else {
            warn!("Connected DRM connector {} has no usable modes.", connector);
            continue;
        };

        let crtc = connector.encoders().iter().find_map(|encoder_handle| {
            let encoder = device.get_encoder(*encoder_handle).ok()?;
            resources
                .filter_crtcs(encoder.possible_crtcs())
                .into_iter()
                .next()
        });
        if let Some(crtc) = crtc {
            return Ok((connector, crtc, mode));
        }
        warn!(
            "Connected DRM connector {} has no compatible CRTC.",
            connector
        );
    }

    Err("No connected DRM output with a compatible CRTC and mode was found.".into())
}

#[cfg(feature = "drm")]
fn create_drm_backend(
    display_handle: &DisplayHandle,
    launch_mode: DrmLaunchMode,
) -> Result<DrmStartup, Box<dyn Error>> {
    require_dedicated_tty(launch_mode)?;

    let (mut session, session_notifier) = LibSeatSession::new()?;
    if !session.is_active() {
        return Err("The libseat session is not active; DRM startup was refused.".into());
    }
    let seat = session.seat();
    let mut input_context =
        Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(session.clone().into());
    input_context
        .udev_assign_seat(&seat)
        .map_err(|_| io::Error::other(format!("Could not assign libinput to {seat}.")))?;
    let device_path = match primary_gpu(&seat)? {
        Some(path) => path,
        None => all_gpus(&seat)?
            .into_iter()
            .next()
            .ok_or_else(|| format!("No DRM GPU was found on {seat}"))?,
    };
    info!(
        "Opening DRM device {} through libseat on {seat}.",
        device_path.display()
    );
    let device_fd = session.open(
        &device_path,
        smithay::reexports::rustix::fs::OFlags::RDWR
            | smithay::reexports::rustix::fs::OFlags::CLOEXEC
            | smithay::reexports::rustix::fs::OFlags::NOCTTY
            | smithay::reexports::rustix::fs::OFlags::NONBLOCK,
    )?;
    let device_fd = DrmDeviceFd::new(DeviceFd::from(device_fd));
    let (device, device_notifier) = DrmDevice::new(device_fd.clone(), false)?;
    let (connector, crtc, drm_mode) = find_connected_output(&device)?;
    let connector_handle = connector.handle();

    let gbm = GbmDevice::new(device_fd.clone())?;
    let egl_display = unsafe { EGLDisplay::new(gbm.clone())? };
    let egl_context = EGLContext::new(&egl_display)?;
    let mut renderer = unsafe { GlesRenderer::new(egl_context)? };
    renderer.bind_wl_display(display_handle)?;
    let renderer_formats = renderer
        .egl_context()
        .dmabuf_render_formats()
        .iter()
        .copied()
        .collect::<Vec<DrmFormat>>();
    if renderer_formats.is_empty() {
        return Err("The DRM renderer reported no dmabuf render formats.".into());
    }

    let allocator = GbmAllocator::new(
        gbm.clone(),
        GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
    );
    let exporter = GbmFramebufferExporter::new(gbm.clone(), None);
    let mut output_manager = DrmOutputManager::new(
        device,
        allocator,
        exporter,
        Some(gbm),
        [Fourcc::Argb8888, Fourcc::Xrgb8888],
        renderer_formats,
    );
    let (physical_width, physical_height) = connector.size().unwrap_or((0, 0));
    let output_name = format!(
        "{}-{}",
        connector.interface().as_str(),
        connector.interface_id()
    );
    let output = Output::new(
        output_name,
        PhysicalProperties {
            size: (physical_width as i32, physical_height as i32).into(),
            subpixel: connector.subpixel().into(),
            make: "Unknown".into(),
            model: "Flowork DRM".into(),
        },
    );
    let mode = Mode::from(drm_mode);
    output.set_preferred(mode);
    output.change_current_state(
        Some(mode),
        Some(Transform::Normal),
        None,
        Some((0, 0).into()),
    );

    type RenderElements = DrmRenderElement;
    let render_elements = DrmOutputRenderElements::<GlesRenderer, RenderElements>::default();
    let planes = output_manager.device().planes(&crtc)?;
    require_dedicated_tty(launch_mode)?;
    if !session.is_active() {
        return Err("The libseat session paused before DRM output initialization.".into());
    }
    let drm_output = output_manager.initialize_output(
        crtc,
        drm_mode,
        &[connector_handle],
        &output,
        Some(planes),
        &mut renderer,
        &render_elements,
    )?;

    Ok(DrmStartup {
        backend: DrmBackend {
            renderer,
            _session: session,
            device_fd,
            output_manager,
            output: drm_output,
            frame_pending: false,
            active: true,
        },
        output,
        session_notifier,
        device_notifier,
        input_context,
    })
}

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
    backend: GraphicsBackend,
    compositor_state: CompositorState,
    shm_state: ShmState,
    xdg_shell_state: XdgShellState,
    xwayland_shell_state: XWaylandShellState,
    xwm: Option<X11Wm>,
    dmabuf_state: DmabufState,
    _dmabuf_global: DmabufGlobal,
    _output_manager_state: OutputManagerState,
    seat_state: SeatState<Self>,
    seat: Seat<Self>,
    pointer: PointerHandle<Self>,
    cursor_image: CursorImageStatus,
    last_pointer_motion_time: u32,
    pointer_motion_logged: bool,
    pointer_hit_test_logged: bool,
    mrflow_shortcut_key_held: bool,
    wayland_display: String,
    #[cfg(feature = "drm")]
    named_cursor_parts: Vec<(Point<i32, Logical>, SolidColorBuffer)>,
    popup_manager: PopupManager,
    input_serials: VecDeque<(Serial, WlSurface)>,
    output: Output,
    space: Space<Window>,
    damage_tracker: OutputDamageTracker,
    shell_pid: Option<u32>,
    shell_executable: Option<std::ffi::OsString>,
    ipc_socket_path: Option<PathBuf>,
    shell_child: Option<Child>,
    exit_requested: bool,
    window_ids: Vec<(u64, Window)>,
    next_window_id: u64,
}

enum NestedIpcRequest<'a> {
    List,
    Focus(&'a str),
    Close(&'a str),
    Logout,
    Restart,
    Invalid,
}

fn parse_nested_ipc_request(request: &str) -> NestedIpcRequest<'_> {
    let mut fields = request.split('\t');
    match (fields.next(), fields.next(), fields.next(), fields.next()) {
        (Some("list"), None, None, None) => NestedIpcRequest::List,
        (Some("focus"), Some(id), None, None) => NestedIpcRequest::Focus(id),
        (Some("close"), Some(id), None, None) => NestedIpcRequest::Close(id),
        (Some("logout"), None, None, None) => NestedIpcRequest::Logout,
        (Some("restart"), None, None, None) => NestedIpcRequest::Restart,
        _ => NestedIpcRequest::Invalid,
    }
}

#[cfg(feature = "drm")]
type FloworkDrmOutputManager = DrmOutputManager<
    GbmAllocator<DrmDeviceFd>,
    GbmFramebufferExporter<DrmDeviceFd>,
    (),
    DrmDeviceFd,
>;

#[cfg(feature = "drm")]
type FloworkDrmOutput =
    DrmOutput<GbmAllocator<DrmDeviceFd>, GbmFramebufferExporter<DrmDeviceFd>, (), DrmDeviceFd>;

#[cfg(feature = "drm")]
struct DrmStartup {
    backend: DrmBackend,
    output: Output,
    session_notifier: LibSeatSessionNotifier,
    device_notifier: DrmDeviceNotifier,
    input_context: Libinput,
}

#[cfg(feature = "drm")]
struct DrmBackend {
    renderer: GlesRenderer,
    _session: LibSeatSession,
    device_fd: DrmDeviceFd,
    output_manager: FloworkDrmOutputManager,
    output: FloworkDrmOutput,
    frame_pending: bool,
    active: bool,
}

#[allow(clippy::large_enum_variant)]
enum GraphicsBackend {
    Winit(WinitGraphicsBackend<GlesRenderer>),
    #[cfg(feature = "drm")]
    Drm(DrmBackend),
}

impl GraphicsBackend {
    fn renderer(&mut self) -> &mut GlesRenderer {
        match self {
            Self::Winit(backend) => backend.renderer(),
            #[cfg(feature = "drm")]
            Self::Drm(backend) => &mut backend.renderer,
        }
    }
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

fn application_work_area(output_geometry: Rectangle<i32, Logical>) -> Rectangle<i32, Logical> {
    let panel_height = TOP_PANEL_HEIGHT.min(output_geometry.size.h.saturating_sub(1).max(0));
    Rectangle::new(
        (
            output_geometry.loc.x,
            output_geometry.loc.y.saturating_add(panel_height),
        )
            .into(),
        (
            output_geometry.size.w.max(0),
            output_geometry.size.h.saturating_sub(panel_height).max(1),
        )
            .into(),
    )
}

fn centered_window_location(
    work_area: Rectangle<i32, Logical>,
    window_size: Size<i32, Logical>,
) -> Point<i32, Logical> {
    let horizontal_space = work_area.size.w.saturating_sub(window_size.w).max(0);
    let vertical_space = work_area.size.h.saturating_sub(window_size.h).max(0);
    (
        work_area.loc.x.saturating_add(horizontal_space / 2),
        work_area.loc.y.saturating_add(vertical_space / 2),
    )
        .into()
}

fn clamp_window_location(
    work_area: Rectangle<i32, Logical>,
    location: Point<i32, Logical>,
    window_size: Size<i32, Logical>,
) -> Point<i32, Logical> {
    let max_x = work_area
        .loc
        .x
        .saturating_add(work_area.size.w.saturating_sub(window_size.w).max(0));
    let max_y = work_area
        .loc
        .y
        .saturating_add(work_area.size.h.saturating_sub(window_size.h).max(0));
    (
        location.x.clamp(work_area.loc.x, max_x),
        location.y.clamp(work_area.loc.y, max_y),
    )
        .into()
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

fn clamp_pointer_location(
    current: Point<f64, Logical>,
    delta: Point<f64, Logical>,
    output_geometry: Rectangle<i32, Logical>,
) -> Point<f64, Logical> {
    let max_x = (output_geometry.loc.x + output_geometry.size.w.saturating_sub(1))
        .max(output_geometry.loc.x) as f64;
    let max_y = (output_geometry.loc.y + output_geometry.size.h.saturating_sub(1))
        .max(output_geometry.loc.y) as f64;
    (
        (current.x + delta.x).clamp(output_geometry.loc.x as f64, max_x),
        (current.y + delta.y).clamp(output_geometry.loc.y as f64, max_y),
    )
        .into()
}

fn compose_render_elements<E>(mut cursor_elements: Vec<E>, space_elements: Vec<E>) -> Vec<E> {
    cursor_elements.extend(space_elements);
    cursor_elements
}

fn configure_nested_wayland_client(command: &mut Command, socket_name: &str) {
    command
        .env("WAYLAND_DISPLAY", socket_name)
        .env_remove("DISPLAY");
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
        let output_geometry = self.space.output_geometry(&self.output)?;
        if output_geometry.size.w <= 0 || output_geometry.size.h <= 0 {
            return None;
        }

        Some(application_work_area(output_geometry).size)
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

    fn is_shell_surface(&self, surface: &WlSurface) -> bool {
        self.space
            .elements()
            .find(|window| window.wl_surface().as_deref() == Some(surface))
            .is_some_and(|window| self.is_shell_window(window))
    }

    fn spawn_nested_shell(&mut self, x11_display: Option<&str>) -> Result<(), Box<dyn Error>> {
        if self.shell_child.is_some() {
            return Ok(());
        }
        let Some(executable) = self.shell_executable.take() else {
            return Ok(());
        };

        let mut command = Command::new(executable);
        configure_nested_wayland_client(&mut command, &self.wayland_display);
        command.env("FLOWORK_NESTED_SHELL", "1");
        if let Some(display) = x11_display {
            command.env("FLOWORK_NESTED_X11_DISPLAY", display);
        }
        if let Some(path) = &self.ipc_socket_path {
            command.env("FLOWORK_NESTED_IPC_SOCKET", path);
        }
        let child = command.spawn()?;
        self.shell_pid = Some(child.id());
        info!("Started nested shell client pid={}", child.id());
        self.shell_child = Some(child);
        Ok(())
    }

    fn map_x11_window(&mut self, surface: X11Surface, location: Option<Point<i32, Logical>>) {
        let existing_window = self
            .space
            .elements()
            .find(|window| window.x11_surface() == Some(&surface))
            .cloned();
        let existing_location = existing_window
            .as_ref()
            .and_then(|window| self.space.element_location(window));
        let is_new_window = existing_window.is_none();
        let window = existing_window.unwrap_or_else(|| Window::new_x11_window(surface.clone()));
        if !self
            .window_ids
            .iter()
            .any(|(_, tracked_window)| tracked_window == &window)
        {
            let id = self.next_window_id;
            self.next_window_id = self.next_window_id.saturating_add(1);
            self.window_ids.push((id, window.clone()));
        }

        let work_area = self
            .space
            .output_geometry(&self.output)
            .map(application_work_area);
        if is_new_window && !surface.is_override_redirect() {
            if let Some(work_area) = work_area {
                let geometry = Rectangle::new((0, 0).into(), work_area.size);
                if let Err(error) = surface.configure(geometry) {
                    warn!(
                        "Could not maximize X11 window {} to the work area: {error}",
                        surface.window_id()
                    );
                }
            }
        }
        let requested_location = location
            .or(existing_location)
            .unwrap_or_else(|| self.new_window_location());
        let location = match work_area {
            Some(area) if surface.is_override_redirect() => {
                clamp_window_location(area, requested_location, surface.geometry().size)
            }
            Some(area) => area.loc,
            None => requested_location,
        };
        self.space.map_element(window.clone(), location, true);
        info!(
            "Mapped X11 window {} ({}) at {},{}",
            surface.window_id(),
            surface.title(),
            location.x,
            location.y
        );
        if let Some(surface) = window.wl_surface().map(|surface| surface.into_owned()) {
            window.set_activated(true);
            if let Some(keyboard) = self.seat.get_keyboard() {
                keyboard.set_focus(
                    self,
                    Some(surface),
                    smithay::utils::SERIAL_COUNTER.next_serial(),
                );
            }
        }
    }

    fn unmap_x11_window(&mut self, surface: &X11Surface) {
        let window = self
            .space
            .elements()
            .find(|window| window.x11_surface() == Some(surface))
            .cloned();
        if let Some(window) = window {
            self.space.unmap_elem(&window);
        }
        self.window_ids
            .retain(|(_, window)| window.x11_surface() != Some(surface));
        self.restore_keyboard_focus();
    }

    fn restore_keyboard_focus(&mut self) {
        let focus = self
            .space
            .elements()
            .rev()
            .find_map(|window| window.wl_surface().map(|surface| surface.into_owned()));
        if let Some(keyboard) = self.seat.get_keyboard() {
            keyboard.set_focus(self, focus, smithay::utils::SERIAL_COUNTER.next_serial());
        }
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
                let (title, app_id) = if let Some(x11_surface) = window.x11_surface() {
                    let title = x11_surface.title();
                    let app_id = x11_surface.class();
                    (Some(title), Some(app_id))
                } else {
                    compositor::with_states(&surface, |states| {
                        let attributes = states
                            .data_map
                            .get::<XdgToplevelSurfaceData>()
                            .expect("xdg_toplevel surface has role attributes")
                            .lock()
                            .expect("xdg_toplevel attributes lock is not poisoned");
                        (attributes.title.clone(), attributes.app_id.clone())
                    })
                };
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
                if let Some(toplevel) = window.toplevel() {
                    toplevel.send_close();
                    Ok(())
                } else if let Some(x11_surface) = window.x11_surface() {
                    x11_surface
                        .close()
                        .map_err(|error| format!("Could not close X11 window: {error}"))
                } else {
                    Err("Application window is no longer open.".to_string())
                }
            }
            _ => Err("Unsupported nested window action.".to_string()),
        }
    }

    fn handle_nested_ipc_request(&mut self, request: &str) -> Value {
        match parse_nested_ipc_request(request) {
            NestedIpcRequest::List => json!({
                "ok": true,
                "windows": self.nested_windows(),
            }),
            NestedIpcRequest::Focus(id) => match self.handle_nested_window_action("focus", id) {
                Ok(()) => json!({"ok": true}),
                Err(error) => json!({"ok": false, "error": error}),
            },
            NestedIpcRequest::Close(id) => match self.handle_nested_window_action("close", id) {
                Ok(()) => json!({"ok": true}),
                Err(error) => json!({"ok": false, "error": error}),
            },
            NestedIpcRequest::Logout => {
                if let Ok(runtime_dir) = std::env::var("XDG_RUNTIME_DIR") {
                    let marker = PathBuf::from(runtime_dir).join("flowork-session.restart");
                    let _ = fs::write(&marker, b"logout\n");
                }
                self.exit_requested = true;
                json!({"ok": true})
            }
            NestedIpcRequest::Restart => {
                if let Ok(runtime_dir) = std::env::var("XDG_RUNTIME_DIR") {
                    let marker = PathBuf::from(runtime_dir).join("flowork-session.restart");
                    match fs::write(&marker, b"restart\n") {
                        Ok(()) => {
                            self.exit_requested = true;
                            json!({"ok": true})
                        }
                        Err(error) => json!({
                            "ok": false,
                            "error": format!("Could not record compositor restart: {error}")
                        }),
                    }
                } else {
                    json!({
                        "ok": false,
                        "error": "XDG_RUNTIME_DIR is required for compositor restart."
                    })
                }
            }
            NestedIpcRequest::Invalid => {
                json!({"ok": false, "error": "Invalid nested IPC request."})
            }
        }
    }

    fn new_window_location(&self) -> Point<i32, Logical> {
        self.space
            .output_geometry(&self.output)
            .map(application_work_area)
            .map(|work_area| work_area.loc)
            .unwrap_or((0, TOP_PANEL_HEIGHT).into())
    }

    fn remember_input_serial(&mut self, serial: Serial, focus: Option<WlSurface>) {
        if let Some(focus) = focus {
            self.input_serials.push_back((serial, focus));
            if self.input_serials.len() > 128 {
                let _ = self.input_serials.pop_front();
            }
        }
    }

    fn launch_mrflow_cli(&self) {
        let mut command = Command::new("alacritty");
        command.args([
            "--class",
            "mrflow-agent,mrflow-agent",
            "--hold",
            "-T",
            "MrFlow",
            "-e",
            "mrflow",
        ]);
        configure_nested_wayland_client(&mut command, &self.wayland_display);
        match command.spawn() {
            Ok(child) => info!("Started MrFlow CLI terminal pid={}", child.id()),
            Err(error) => warn!("Could not launch MrFlow CLI terminal: {error}"),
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
        let work_area = application_work_area(self.space.output_geometry(&self.output)?);
        let output_bounds =
            Rectangle::new(work_area.loc - parent_geometry_location, work_area.size);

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

    fn refresh_pointer_focus(&mut self) {
        let location = self.pointer.current_location();
        let under = self
            .surface_under(location)
            .map(|(_, surface, surface_location)| (surface, surface_location.to_f64()));
        let focus_changed = match (&under, self.pointer.current_focus()) {
            (Some((surface, _)), Some(focus)) => surface != &focus,
            (Some(_), None) | (None, Some(_)) => true,
            (None, None) => false,
        };
        if focus_changed {
            let pointer = self.pointer.clone();
            let serial = smithay::utils::SERIAL_COUNTER.next_serial();
            let time = self.last_pointer_motion_time;
            pointer.motion(
                self,
                under,
                &MotionEvent {
                    location,
                    serial,
                    time,
                },
            );
            pointer.frame(self);
        }
    }

    fn handle_input<B: InputBackend>(&mut self, event: InputEvent<B>) {
        match event {
            InputEvent::Keyboard { event } => {
                let keyboard = self
                    .seat
                    .get_keyboard()
                    .expect("nested seat keyboard was initialized");
                let serial = smithay::utils::SERIAL_COUNTER.next_serial();
                let key_code = event.key_code();
                let key_state = event.state();
                let time = Event::time_msec(&event);
                let _ = keyboard.input(
                    self,
                    key_code,
                    key_state,
                    serial,
                    time,
                    |state, modifiers, key| {
                        let is_shortcut_press = key_state == BackendKeyState::Pressed
                            && is_mrflow_cli_shortcut(
                                key.raw_latin_sym_or_raw_current_sym(),
                                modifiers.ctrl,
                            );
                        if state.mrflow_shortcut_key_held || is_shortcut_press {
                            if key_state == BackendKeyState::Pressed
                                && !state.mrflow_shortcut_key_held
                            {
                                state.mrflow_shortcut_key_held = true;
                                state.launch_mrflow_cli();
                            } else if key_state == BackendKeyState::Released {
                                state.mrflow_shortcut_key_held = false;
                            }
                            FilterResult::Intercept(())
                        } else {
                            if key_state == BackendKeyState::Pressed {
                                state.remember_input_serial(serial, keyboard.current_focus());
                            }
                            FilterResult::Forward::<()>
                        }
                    },
                );
            }
            InputEvent::PointerMotion { event } => {
                let time = Event::time_msec(&event);
                self.last_pointer_motion_time = time;
                if !self.pointer_motion_logged {
                    info!("Libinput delivered pointer motion to the compositor.");
                    self.pointer_motion_logged = true;
                }
                let Some(output_geometry) = self.space.output_geometry(&self.output) else {
                    return;
                };
                let current = self.pointer.current_location();
                let delta = event.delta();
                let location = clamp_pointer_location(current, delta, output_geometry);
                let under = self
                    .surface_under(location)
                    .map(|(_, surface, surface_location)| (surface, surface_location.to_f64()));
                if under.is_some() && !self.pointer_hit_test_logged {
                    info!(
                        "Pointer hit-test found a surface after shell mapping at ({:.1}, {:.1}).",
                        location.x, location.y
                    );
                    self.pointer_hit_test_logged = true;
                }
                let pointer = self.pointer.clone();
                pointer.motion(
                    self,
                    under,
                    &MotionEvent {
                        location,
                        serial: smithay::utils::SERIAL_COUNTER.next_serial(),
                        time,
                    },
                );
                pointer.frame(self);
            }
            InputEvent::PointerMotionAbsolute { event } => {
                let time = Event::time_msec(&event);
                self.last_pointer_motion_time = time;
                if !self.pointer_motion_logged {
                    info!("Libinput delivered absolute pointer motion to the compositor.");
                    self.pointer_motion_logged = true;
                }
                let Some(output_geometry) = self.space.output_geometry(&self.output) else {
                    return;
                };
                let location =
                    event.position_transformed(output_geometry.size) + output_geometry.loc.to_f64();
                let under = self
                    .surface_under(location)
                    .map(|(_, surface, surface_location)| (surface, surface_location.to_f64()));
                if under.is_some() && !self.pointer_hit_test_logged {
                    info!(
                        "Pointer hit-test found a surface after shell mapping at ({:.1}, {:.1}).",
                        location.x, location.y
                    );
                    self.pointer_hit_test_logged = true;
                }
                let pointer = self.pointer.clone();
                pointer.motion(
                    self,
                    under,
                    &MotionEvent {
                        location,
                        serial: smithay::utils::SERIAL_COUNTER.next_serial(),
                        time,
                    },
                );
                pointer.frame(self);
            }
            InputEvent::PointerButton { event } => {
                let location = self.pointer.current_location();
                let time = Event::time_msec(&event);
                self.last_pointer_motion_time = time;
                let under = self.surface_under(location);
                let hit_surface = under.as_ref().map(|(_, s, _)| s.clone());
                let pointer = self.pointer.clone();
                let current_focus = pointer.current_focus();
                let focus_matches = match (&hit_surface, &current_focus) {
                    (Some(hit), Some(focus)) => hit == focus,
                    (None, None) => true,
                    _ => false,
                };
                if !focus_matches {
                    let motion_under = under.as_ref().map(|(_, surface, surface_location)| {
                        (surface.clone(), surface_location.to_f64())
                    });
                    let motion_serial = smithay::utils::SERIAL_COUNTER.next_serial();
                    pointer.motion(
                        self,
                        motion_under,
                        &MotionEvent {
                            location,
                            serial: motion_serial,
                            time,
                        },
                    );
                    pointer.frame(self);
                }
                info!(
                    "Pointer button: code={}, state={:?}, loc=({:.1}, {:.1}), hit_test={}, focus={}, target_matched={}",
                    event.button_code(),
                    event.state(),
                    location.x,
                    location.y,
                    hit_surface.is_some(),
                    pointer.current_focus().is_some(),
                    focus_matches
                );
                let mut keyboard_focus = None;
                if event.state() == BackendButtonState::Pressed {
                    if let Some((ref window, _, _)) = under {
                        self.space.raise_element(window, true);
                        keyboard_focus = window.wl_surface().map(|surface| surface.into_owned());
                    }
                }

                let button_serial = smithay::utils::SERIAL_COUNTER.next_serial();
                self.remember_input_serial(button_serial, pointer.current_focus());
                let state = wl_pointer::ButtonState::from(event.state());
                pointer.button(
                    self,
                    &ButtonEvent {
                        button: event.button_code(),
                        state: state
                            .try_into()
                            .expect("valid Wayland pointer button state"),
                        serial: button_serial,
                        time,
                    },
                );
                pointer.frame(self);
                if event.state() == BackendButtonState::Pressed {
                    if let (Some(keyboard), Some(keyboard_focus)) =
                        (self.seat.get_keyboard(), keyboard_focus)
                    {
                        let kb_serial = smithay::utils::SERIAL_COUNTER.next_serial();
                        keyboard.set_focus(self, Some(keyboard_focus), kb_serial);
                    }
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

fn is_mrflow_cli_shortcut(key: Option<Keysym>, ctrl_pressed: bool) -> bool {
    ctrl_pressed
        && key.is_some_and(|key| {
            key == Keysym::from(keysyms::KEY_m) || key == Keysym::from(keysyms::KEY_M)
        })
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
        if let Some(state) = client.get_data::<WaylandClientState>() {
            &state.compositor_state
        } else {
            &client
                .get_data::<XWaylandClientData>()
                .expect("client was not initialized as a Wayland or XWayland client")
                .compositor_state
        }
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        self.popup_manager.commit(surface);

        let window = self
            .space
            .elements()
            .find(|window| window.wl_surface().as_deref() == Some(surface))
            .cloned();
        let window_committed = window.is_some();
        if let Some(window) = window {
            window.on_commit();
            if !self.is_shell_window(&window) {
                if let Some(work_area) = self
                    .space
                    .output_geometry(&self.output)
                    .map(application_work_area)
                {
                    let geometry = window.geometry();
                    if geometry.size.w > 0 && geometry.size.h > 0 {
                        let location = centered_window_location(work_area, geometry.size);
                        if self.space.element_location(&window) != Some(location) {
                            self.space.map_element(window.clone(), location, false);
                        }
                    }
                }
            }
            if let Some(toplevel) = window.toplevel() {
                if !toplevel.is_initial_configure_sent() {
                    if !self.is_shell_window(&window) {
                        let (min_size, max_size) = toplevel_size_hints(surface);
                        toplevel.with_pending_state(|state| {
                            if !state.states.contains(xdg_toplevel::State::Maximized) {
                                if let Some(size) = state.size {
                                    state.size = Some(constrain_window_size(
                                        (size.w, size.h),
                                        min_size,
                                        max_size,
                                    ));
                                }
                            }
                        });
                    }
                    toplevel.send_configure();
                }
            }
        }
        if window_committed {
            self.refresh_pointer_focus();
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

    fn cursor_image(&mut self, _seat: &Seat<Self>, image: CursorImageStatus) {
        match &image {
            CursorImageStatus::Hidden => info!("Client requested a hidden pointer cursor."),
            CursorImageStatus::Named(icon) => {
                info!("Client requested named pointer cursor {icon:?}.")
            }
            CursorImageStatus::Surface(_) => {
                info!("Client supplied a Wayland pointer cursor surface.")
            }
        }
        self.cursor_image = image;
    }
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
                } else {
                    state.states.set(xdg_toplevel::State::Maximized);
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
        if !self.is_shell_surface(surface.wl_surface()) {
            info!("Ignoring resize request; application windows fill the work area.");
            return;
        }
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
        if !self.is_shell_surface(surface.wl_surface()) {
            info!("Ignoring move request; application windows stay centered in the work area.");
            return;
        }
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

impl XWaylandShellHandler for FloworkState {
    fn xwayland_shell_state(&mut self) -> &mut XWaylandShellState {
        &mut self.xwayland_shell_state
    }

    fn surface_associated(&mut self, _xwm: XwmId, _surface: WlSurface, window: X11Surface) {
        if window.is_mapped() {
            self.map_x11_window(window, None);
        }
    }
}

impl XwmHandler for FloworkState {
    fn xwm_state(&mut self, _xwm: XwmId) -> &mut X11Wm {
        self.xwm
            .as_mut()
            .expect("X11 window-manager events require an active XWayland server")
    }

    fn new_window(&mut self, _xwm: XwmId, window: X11Surface) {
        info!("XWayland created X11 window {}.", window.window_id());
    }

    fn new_override_redirect_window(&mut self, _xwm: XwmId, window: X11Surface) {
        info!(
            "XWayland created override-redirect window {}.",
            window.window_id()
        );
    }

    fn map_window_request(&mut self, _xwm: XwmId, window: X11Surface) {
        if let Err(error) = window.set_mapped(true) {
            warn!("Could not map X11 window {}: {error}", window.window_id());
            return;
        }
        self.map_x11_window(window, None);
    }

    fn mapped_override_redirect_window(&mut self, _xwm: XwmId, window: X11Surface) {
        let location = window.geometry().loc;
        self.map_x11_window(window, Some(location));
    }

    fn unmapped_window(&mut self, _xwm: XwmId, window: X11Surface) {
        self.unmap_x11_window(&window);
    }

    fn destroyed_window(&mut self, _xwm: XwmId, window: X11Surface) {
        self.unmap_x11_window(&window);
    }

    fn configure_request(
        &mut self,
        _xwm: XwmId,
        window: X11Surface,
        _x: Option<i32>,
        _y: Option<i32>,
        _width: Option<u32>,
        _height: Option<u32>,
        _reorder: Option<Reorder>,
    ) {
        if window.is_override_redirect() {
            return;
        }

        let Some(work_area) = self
            .space
            .output_geometry(&self.output)
            .map(application_work_area)
        else {
            warn!(
                "Could not maximize X11 window {} because the output has no work area.",
                window.window_id()
            );
            return;
        };
        let geometry = Rectangle::new((0, 0).into(), work_area.size);
        if let Err(error) = window.configure(geometry) {
            warn!(
                "Could not keep X11 window {} maximized to the work area: {error}",
                window.window_id()
            );
        }
    }

    fn configure_notify(
        &mut self,
        _xwm: XwmId,
        window: X11Surface,
        geometry: Rectangle<i32, Logical>,
        _above: Option<smithay::xwayland::xwm::X11Window>,
    ) {
        if window.is_override_redirect() {
            self.map_x11_window(window, Some(geometry.loc));
        }
    }

    fn resize_request(
        &mut self,
        _xwm: XwmId,
        _window: X11Surface,
        _button: u32,
        _resize_edge: ResizeEdge,
    ) {
    }

    fn move_request(&mut self, _xwm: XwmId, _window: X11Surface, _button: u32) {}

    fn send_selection(
        &mut self,
        _xwm: XwmId,
        _selection: SelectionTarget,
        _mime_type: String,
        _fd: OwnedFd,
    ) {
        warn!("XWayland clipboard transfers are not supported yet.");
    }
}

delegate_compositor!(FloworkState);
smithay::delegate_dmabuf!(FloworkState);
delegate_output!(FloworkState);
delegate_seat!(FloworkState);
delegate_shm!(FloworkState);
delegate_xdg_shell!(FloworkState);
smithay::delegate_xwayland_shell!(FloworkState);

fn create_wayland_loop(
) -> Result<(EventLoop<'static, FloworkState>, DisplayHandle, String), Box<dyn Error>> {
    let event_loop = EventLoop::<FloworkState>::try_new()?;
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

    Ok((event_loop, display_handle, socket_name))
}

#[allow(clippy::type_complexity)]
fn create_state(
    mut backend: GraphicsBackend,
    output: Output,
    display_handle: &DisplayHandle,
    loop_handle: &LoopHandle<'_, FloworkState>,
    socket_name: &str,
    seat_name: &str,
) -> Result<(FloworkState, Option<SocketPathCleanup>), Box<dyn Error>> {
    output.create_global::<FloworkState>(display_handle);

    let compositor_state = CompositorState::new::<FloworkState>(display_handle);
    let mut shm_state = ShmState::new::<FloworkState>(display_handle, vec![]);
    shm_state.update_formats(backend.renderer().shm_formats());
    let mut dmabuf_state = DmabufState::new();
    let dmabuf_global = dmabuf_state
        .create_global::<FloworkState>(display_handle, backend.renderer().dmabuf_formats());
    let xdg_shell_state = XdgShellState::new::<FloworkState>(display_handle);
    let xwayland_shell_state = XWaylandShellState::new::<FloworkState>(display_handle);
    let output_manager_state =
        OutputManagerState::new_with_xdg_output::<FloworkState>(display_handle);
    let mut seat_state = SeatState::new();
    let mut seat = seat_state.new_wl_seat(display_handle, seat_name);
    let pointer = seat.add_pointer();
    seat.add_keyboard(XkbConfig::default(), 200, 25)?;
    let mut space = Space::default();
    space.map_output(&output, (0, 0));
    let damage_tracker = OutputDamageTracker::from_output(&output);
    let shell_executable = std::env::var_os("FLOWORK_SHELL_EXECUTABLE");
    let mut ipc_socket_cleanup = None;
    let ipc_socket_path = if shell_executable.is_some() {
        let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .ok_or("XDG_RUNTIME_DIR is required for nested shell IPC")?;
        let path = runtime_dir.join(format!("flowork-nested-{}.sock", std::process::id()));
        let listener = UnixListener::bind(&path)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        ipc_socket_cleanup = Some(SocketPathCleanup(path.clone()));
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
                    Err(error) => warn!("Could not encode nested IPC response: {error}"),
                }
            },
        )?;
        Some(path)
    } else {
        None
    };
    let state = FloworkState {
        display_handle: display_handle.clone(),
        backend,
        compositor_state,
        shm_state,
        xdg_shell_state,
        xwayland_shell_state,
        xwm: None,
        dmabuf_state,
        _dmabuf_global: dmabuf_global,
        _output_manager_state: output_manager_state,
        seat_state,
        seat,
        pointer,
        cursor_image: CursorImageStatus::default_named(),
        last_pointer_motion_time: 0,
        pointer_motion_logged: false,
        pointer_hit_test_logged: false,
        mrflow_shortcut_key_held: false,
        wayland_display: socket_name.to_owned(),
        #[cfg(feature = "drm")]
        named_cursor_parts: vec![
            (
                Point::from((-6, -6)),
                SolidColorBuffer::new((3, 13), [0.0, 0.0, 0.0, 1.0]),
            ),
            (
                Point::from((-6, -6)),
                SolidColorBuffer::new((13, 3), [0.0, 0.0, 0.0, 1.0]),
            ),
            (
                Point::from((-5, -5)),
                SolidColorBuffer::new((1, 11), [1.0, 1.0, 1.0, 1.0]),
            ),
            (
                Point::from((-5, -5)),
                SolidColorBuffer::new((11, 1), [1.0, 1.0, 1.0, 1.0]),
            ),
        ],
        popup_manager: PopupManager::default(),
        input_serials: VecDeque::new(),
        output,
        space,
        damage_tracker,
        shell_pid: None,
        shell_executable,
        ipc_socket_path,
        shell_child: None,
        exit_requested: false,
        window_ids: Vec::new(),
        next_window_id: 1,
    };

    Ok((state, ipc_socket_cleanup))
}

fn start_xwayland(
    display_handle: &DisplayHandle,
    loop_handle: &LoopHandle<'static, FloworkState>,
) -> Result<(), Box<dyn Error>> {
    let (xwayland, client) = XWayland::spawn(
        display_handle,
        None,
        std::iter::empty::<(String, String)>(),
        true,
        Stdio::null(),
        Stdio::inherit(),
        |_| {},
    )?;
    let wm_loop_handle = loop_handle.clone();
    loop_handle.insert_source(xwayland, move |event, _, state| match event {
        XWaylandEvent::Ready {
            x11_socket,
            display_number,
        } => match X11Wm::start_wm(wm_loop_handle.clone(), x11_socket, client.clone()) {
            Ok(xwm) => {
                state.xwm = Some(xwm);
                let x11_display = format!(":{display_number}");
                info!("Nested XWayland server ready on DISPLAY={x11_display}");
                if let Err(error) = state.spawn_nested_shell(Some(&x11_display)) {
                    warn!("Could not start the nested shell client: {error}");
                }
            }
            Err(error) => {
                warn!("Could not start the nested X11 window manager: {error}");
                if let Err(error) = state.spawn_nested_shell(None) {
                    warn!("Could not start the nested shell client: {error}");
                }
            }
        },
        XWaylandEvent::Error => {
            warn!("XWayland failed to start; X11 applications will be unavailable.");
            if let Err(error) = state.spawn_nested_shell(None) {
                warn!("Could not start the nested shell client: {error}");
            }
        }
    })?;
    Ok(())
}

fn run_winit() -> Result<(), Box<dyn Error>> {
    let (mut event_loop, display_handle, socket_name) = create_wayland_loop()?;
    let loop_handle = event_loop.handle();

    let attributes = WindowAttributes::default()
        .with_title("Flowork Smithay - Nested Compositor")
        .with_inner_size(LogicalSize::new(1280.0, 720.0))
        .with_resizable(true);
    let (mut winit_backend, mut window_events) =
        winit::init_from_attributes::<GlesRenderer>(attributes)?;
    winit_backend.renderer().bind_wl_display(&display_handle)?;
    let mode = Mode {
        size: winit_backend.window_size(),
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
    output.change_current_state(
        Some(mode),
        Some(Transform::Flipped180),
        None,
        Some((0, 0).into()),
    );
    output.set_preferred(mode);

    let (mut state, _ipc_socket_cleanup) = create_state(
        GraphicsBackend::Winit(winit_backend),
        output,
        &display_handle,
        &loop_handle,
        &socket_name,
        "flowork-nested",
    )?;
    start_xwayland(&display_handle, &loop_handle)?;

    info!("Nested Wayland socket ready: {socket_name}");
    info!("Connect a client with WAYLAND_DISPLAY={socket_name}; close the window to exit.");

    let mut running = true;
    let start_time = Instant::now();
    while running && !state.exit_requested {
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
        let backend = match &mut state.backend {
            GraphicsBackend::Winit(backend) => backend,
            #[cfg(feature = "drm")]
            GraphicsBackend::Drm(_) => {
                return Err("The DRM backend cannot be run through the Winit event loop.".into());
            }
        };
        let (renderer, mut framebuffer) = backend.bind()?;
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
            backend.submit(Some(damage))?;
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

    if let Some(child) = state.shell_child.as_mut() {
        if child.try_wait()?.is_none() {
            child.kill()?;
        }
        let _ = child.wait()?;
    }

    Ok(())
}

#[cfg(feature = "drm")]
fn render_drm_frame(state: &mut FloworkState, frame_time: Duration) -> Result<(), Box<dyn Error>> {
    let cursor_visible = !matches!(&state.cursor_image, CursorImageStatus::Hidden);
    let cursor = match &state.cursor_image {
        CursorImageStatus::Surface(surface) => {
            let hotspot = compositor::with_states(surface, |states| {
                states
                    .data_map
                    .get::<CursorImageSurfaceData>()
                    .map(|data| data.lock().unwrap().hotspot)
            })
            .unwrap_or_default();
            Some((
                surface.clone(),
                state.pointer.current_location() - hotspot.to_f64(),
            ))
        }
        CursorImageStatus::Hidden | CursorImageStatus::Named(_) => None,
    };
    let GraphicsBackend::Drm(backend) = &mut state.backend else {
        return Err("The DRM frame loop received a non-DRM backend.".into());
    };
    if !backend.active || backend.frame_pending {
        return Ok(());
    }

    let output_scale = state.output.current_scale().fractional_scale();
    let mut cursor_elements = Vec::new();
    if cursor_visible {
        // DRM elements composite in reverse order, so put the fallback before the client cursor.
        let pointer_location = state
            .pointer
            .current_location()
            .to_physical_precise_round(output_scale);
        for (offset, buffer) in &state.named_cursor_parts {
            let location = pointer_location + offset.to_physical_precise_round(output_scale);
            cursor_elements.push(DrmRenderElement::CursorShape(
                SolidColorRenderElement::from_buffer(
                    buffer,
                    location,
                    output_scale,
                    1.0,
                    Kind::Cursor,
                ),
            ));
        }
    }
    if let Some((surface, location)) = cursor {
        let cursor_location = location.to_physical_precise_round(output_scale);
        cursor_elements.extend(render_elements_from_surface_tree::<_, DrmRenderElement>(
            &mut backend.renderer,
            &surface,
            cursor_location,
            output_scale,
            1.0,
            Kind::Cursor,
        ));
    }
    let space_elements =
        space_render_elements(&mut backend.renderer, [&state.space], &state.output, 1.0)?
            .into_iter()
            .map(DrmRenderElement::Space)
            .collect::<Vec<_>>();
    let elements = compose_render_elements(cursor_elements, space_elements);
    let frame_result = backend.output.render_frame(
        &mut backend.renderer,
        &elements,
        [0.055, 0.075, 0.105, 1.0],
        FrameFlags::empty(),
    )?;
    if frame_result.is_empty {
        return Ok(());
    }
    if frame_result.needs_sync() {
        if let PrimaryPlaneElement::Swapchain(element) = &frame_result.primary_element {
            element.sync.wait()?;
        }
    }
    backend.output.queue_frame(())?;
    backend.frame_pending = true;

    let output = state.output.clone();
    for window in state.space.elements() {
        window.send_frame(
            &output,
            frame_time,
            Some(Duration::from_millis(16)),
            |_, _| Some(output.clone()),
        );
    }
    Ok(())
}

#[cfg(feature = "drm")]
fn run_drm(timeout: Option<Duration>, launch_mode: DrmLaunchMode) -> Result<(), Box<dyn Error>> {
    require_dedicated_tty(launch_mode)?;
    let (mut event_loop, display_handle, socket_name) = create_wayland_loop()?;
    let loop_handle = event_loop.handle();
    let startup = create_drm_backend(&display_handle, launch_mode)?;
    let seat_name = startup.backend._session.seat();
    let (mut state, _ipc_socket_cleanup) = create_state(
        GraphicsBackend::Drm(startup.backend),
        startup.output,
        &display_handle,
        &loop_handle,
        &socket_name,
        &seat_name,
    )?;
    start_xwayland(&display_handle, &loop_handle)?;

    let input_token = loop_handle.insert_source(
        LibinputInputBackend::new(startup.input_context.clone()),
        |event, _, state| state.handle_input(event),
    )?;
    let mut input_context = startup.input_context;
    let session_token =
        loop_handle.insert_source(startup.session_notifier, move |event, _, state| {
            let GraphicsBackend::Drm(backend) = &mut state.backend else {
                return;
            };
            match event {
                SessionEvent::PauseSession => {
                    input_context.suspend();
                    backend.output_manager.pause();
                    backend.active = false;
                    backend.frame_pending = false;
                    info!("libseat paused the DRM session; rendering and input are suspended.");
                }
                SessionEvent::ActivateSession => {
                    if let Err(error) = input_context.resume() {
                        warn!("Could not resume libinput after VT activation: {error:?}");
                    }
                    match backend.output_manager.activate(false) {
                        Ok(()) => {
                            backend.active = true;
                            backend.frame_pending = false;
                            info!("libseat activated the DRM session; rendering resumed.");
                        }
                        Err(error) => {
                            backend.active = false;
                            warn!("Could not reactivate the DRM output: {error}");
                        }
                    }
                }
            }
        })?;
    let device_token =
        loop_handle.insert_source(startup.device_notifier, |event, _, state| match event {
            DrmEvent::VBlank(crtc) => {
                let GraphicsBackend::Drm(backend) = &mut state.backend else {
                    return;
                };
                if crtc == backend.output.crtc() {
                    if let Err(error) = backend.output.frame_submitted() {
                        backend.frame_pending = false;
                        warn!("Could not release the completed DRM frame: {error}");
                    } else {
                        backend.frame_pending = false;
                    }
                }
            }
            DrmEvent::Error(error) => warn!("DRM device event failed: {error}"),
        })?;

    let shutdown = Arc::new(AtomicBool::new(false));
    signal_flag::register(SIGINT, Arc::clone(&shutdown))?;
    signal_flag::register(SIGTERM, Arc::clone(&shutdown))?;
    match timeout {
        Some(timeout) => info!(
            "DRM Wayland socket ready: {socket_name}. Test run is bounded to {} seconds.",
            timeout.as_secs()
        ),
        None => info!("Persistent DRM Wayland session ready on tty1: {socket_name}."),
    }
    let started = Instant::now();
    let run_result = (|| -> Result<(), Box<dyn Error>> {
        while !shutdown.load(Ordering::Relaxed)
            && !state.exit_requested
            && timeout.map_or(true, |limit| started.elapsed() < limit)
        {
            event_loop.dispatch(Some(Duration::from_millis(8)), &mut state)?;
            state.space.refresh();
            state.popup_manager.cleanup();
            render_drm_frame(&mut state, started.elapsed())?;
            state.display_handle.flush_clients()?;
        }
        Ok(())
    })();

    let shell_shutdown_result = if let Some(child) = state.shell_child.as_mut() {
        (|| -> Result<(), Box<dyn Error>> {
            if child.try_wait()?.is_none() {
                child.kill()?;
            }
            let _ = child.wait()?;
            Ok(())
        })()
    } else {
        Ok(())
    };
    if timeout.is_none() {
        info!("Persistent DRM session is shutting down.");
    }
    loop_handle.remove(device_token);
    loop_handle.remove(session_token);
    loop_handle.remove(input_token);
    let (mut session, device_fd) = match &mut state.backend {
        GraphicsBackend::Drm(backend) => {
            backend.output_manager.pause();
            (backend._session.clone(), backend.device_fd.clone())
        }
        GraphicsBackend::Winit(_) => {
            return Err("The DRM runner lost ownership of its DRM backend.".into());
        }
    };
    drop(state);
    let device_fd = {
        let owned_device = device_fd.device_fd();
        drop(device_fd);
        owned_device
    };
    let close_result = (|| -> Result<(), Box<dyn Error>> {
        let device_fd = device_fd
            .try_into()
            .map_err(|_| io::Error::other("DRM device is still referenced during shutdown."))?;
        session.close(device_fd)?;
        Ok(())
    })();
    shell_shutdown_result?;
    close_result?;
    run_result?;
    info!("DRM session ended; compositor resources are released.");
    Ok(())
}

enum RunMode {
    Winit,
    Drm {
        timeout: Option<Duration>,
        launch_mode: DrmLaunchMode,
    },
    Help,
}

fn parse_run_mode(args: &[String]) -> Result<RunMode, Box<dyn Error>> {
    let mut backend = None;
    let mut timeout_secs = None;
    let mut login_session = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--help" | "-h" if args.len() == 1 => return Ok(RunMode::Help),
            "--backend" if backend.is_none() && index + 1 < args.len() => {
                backend = Some(args[index + 1].as_str());
                index += 2;
            }
            "--timeout-seconds" if timeout_secs.is_none() && index + 1 < args.len() => {
                let seconds: u64 = args[index + 1].parse()?;
                if !(1..=60).contains(&seconds) {
                    return Err("DRM timeout must be between 1 and 60 seconds.".into());
                }
                timeout_secs = Some(seconds);
                index += 2;
            }
            "--session" if !login_session => {
                login_session = true;
                index += 1;
            }
            option => return Err(format!("Unknown or incomplete option: {option}").into()),
        }
    }

    match (backend.unwrap_or("winit"), timeout_secs, login_session) {
        ("winit", None, false) => Ok(RunMode::Winit),
        ("winit", Some(_), _) => Err("--timeout-seconds is only valid with --backend drm.".into()),
        ("winit", None, true) => Err("--session is only valid with --backend drm.".into()),
        ("drm", Some(seconds), false) => Ok(RunMode::Drm {
            timeout: Some(Duration::from_secs(seconds)),
            launch_mode: DrmLaunchMode::BoundedTest,
        }),
        ("drm", None, true) => Ok(RunMode::Drm {
            timeout: None,
            launch_mode: DrmLaunchMode::LoginSession,
        }),
        ("drm", Some(_), true) => {
            Err("--session and --timeout-seconds cannot be used together.".into())
        }
        ("drm", None, false) => {
            Err("The DRM backend requires either --timeout-seconds (1-60) or --session.".into())
        }
        (name, _, _) => Err(format!("Unknown compositor backend: {name}").into()),
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt().with_target(false).init();
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    match parse_run_mode(&args)? {
        RunMode::Winit => run_winit(),
        RunMode::Drm {
            timeout,
            launch_mode,
        } => {
            #[cfg(feature = "drm")]
            {
                run_drm(timeout, launch_mode)
            }
            #[cfg(not(feature = "drm"))]
            {
                let _ = (timeout, launch_mode);
                Err("The DRM backend is not enabled; rebuild with --features drm.".into())
            }
        }
        RunMode::Help => {
            println!(
                "Usage: flowork-compositor [--backend winit]\n       flowork-compositor --backend drm --timeout-seconds <1-60>\n       flowork-compositor --backend drm --session\n\nThe default Winit backend runs nested. Bounded DRM tests require active tty3; persistent DRM sessions require the direct local login on tty1."
            );
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_ipc_accepts_logout_without_arguments() {
        assert!(matches!(
            parse_nested_ipc_request("logout"),
            NestedIpcRequest::Logout
        ));
        assert!(matches!(
            parse_nested_ipc_request("logout\t1"),
            NestedIpcRequest::Invalid
        ));
        assert!(matches!(
            parse_nested_ipc_request("restart"),
            NestedIpcRequest::Restart
        ));
        assert!(matches!(
            parse_nested_ipc_request("restart\t1"),
            NestedIpcRequest::Invalid
        ));
        assert!(matches!(
            parse_nested_ipc_request("focus\t7"),
            NestedIpcRequest::Focus("7")
        ));
    }

    #[test]
    fn winit_remains_the_default_backend() {
        assert!(matches!(parse_run_mode(&[]), Ok(RunMode::Winit)));
        assert!(matches!(
            parse_run_mode(&["--backend".into(), "winit".into()]),
            Ok(RunMode::Winit)
        ));
    }

    #[test]
    fn mrflow_cli_shortcut_requires_control_and_m_key() {
        assert!(is_mrflow_cli_shortcut(
            Some(Keysym::from(keysyms::KEY_m)),
            true
        ));
        assert!(is_mrflow_cli_shortcut(
            Some(Keysym::from(keysyms::KEY_M)),
            true
        ));
        assert!(!is_mrflow_cli_shortcut(
            Some(Keysym::from(keysyms::KEY_m)),
            false
        ));
        assert!(!is_mrflow_cli_shortcut(
            Some(Keysym::from(keysyms::KEY_a)),
            true
        ));
        assert!(!is_mrflow_cli_shortcut(None, true));
    }

    #[test]
    fn nested_wayland_clients_use_private_wayland_and_drop_host_display() {
        let mut command = Command::new("env");
        command
            .env("DISPLAY", ":host")
            .env("WAYLAND_DISPLAY", "wayland-host");
        configure_nested_wayland_client(&mut command, "wayland-flowork");

        let output = command.output().expect("env command should launch");
        assert!(output.status.success());
        let environment = String::from_utf8(output.stdout).expect("env output is UTF-8");
        assert!(environment
            .lines()
            .any(|entry| entry == "WAYLAND_DISPLAY=wayland-flowork"));
        assert!(!environment
            .lines()
            .any(|entry| entry.starts_with("DISPLAY=")));
    }

    #[test]
    fn drm_supports_bounded_tests_and_a_guarded_login_session() {
        assert!(matches!(
            parse_run_mode(&[
                "--backend".into(),
                "drm".into(),
                "--timeout-seconds".into(),
                "45".into(),
            ]),
            Ok(RunMode::Drm {
                timeout: Some(timeout),
                launch_mode: DrmLaunchMode::BoundedTest
            }) if timeout == Duration::from_secs(45)
        ));
        assert!(matches!(
            parse_run_mode(&[
                "--backend".into(),
                "drm".into(),
                "--timeout-seconds".into(),
                "60".into(),
            ]),
            Ok(RunMode::Drm {
                timeout: Some(timeout),
                launch_mode: DrmLaunchMode::BoundedTest
            }) if timeout == Duration::from_secs(60)
        ));
        assert!(matches!(
            parse_run_mode(&["--backend".into(), "drm".into(), "--session".into(),]),
            Ok(RunMode::Drm {
                timeout: None,
                launch_mode: DrmLaunchMode::LoginSession
            })
        ));
        assert!(parse_run_mode(&["--backend".into(), "drm".into()]).is_err());
        assert!(parse_run_mode(&[
            "--backend".into(),
            "drm".into(),
            "--session".into(),
            "--timeout-seconds".into(),
            "45".into(),
        ])
        .is_err());
        assert!(parse_run_mode(&["--session".into()]).is_err());
        assert!(parse_run_mode(&[
            "--backend".into(),
            "drm".into(),
            "--timeout-seconds".into(),
            "0".into(),
        ])
        .is_err());
        assert!(parse_run_mode(&[
            "--backend".into(),
            "drm".into(),
            "--timeout-seconds".into(),
            "61".into(),
        ])
        .is_err());
    }

    #[test]
    fn persistent_drm_only_accepts_direct_tty_or_wayland_session_leaders() {
        assert!(process_matches_login_session("tty", 180072, 180072, 180184));
        assert!(process_matches_login_session("wayland", 949, 928, 949));
        assert!(!process_matches_login_session("tty", 949, 928, 180184));
        assert!(!process_matches_login_session("wayland", 949, 928, 1168));
        assert!(!process_matches_login_session("x11", 949, 928, 949));
    }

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
    fn application_work_area_fills_the_output_below_the_top_panel() {
        let output = Rectangle::new((0, 0).into(), (1920, 1080).into());

        assert_eq!(
            application_work_area(output),
            Rectangle::new((0, TOP_PANEL_HEIGHT).into(), (1920, 1030).into())
        );
    }

    #[test]
    fn application_work_area_preserves_output_origin_and_nonzero_height() {
        let offset_output = Rectangle::new((200, 30).into(), (1280, 720).into());
        assert_eq!(
            application_work_area(offset_output),
            Rectangle::new((200, 80).into(), (1280, 670).into())
        );

        let short_output = Rectangle::new((0, 0).into(), (800, 20).into());
        assert_eq!(
            application_work_area(short_output),
            Rectangle::new((0, 19).into(), (800, 1).into())
        );
    }

    #[test]
    fn undersized_windows_are_centered_inside_the_work_area() {
        let work_area = Rectangle::new((80, 50).into(), (1280, 670).into());
        assert_eq!(
            centered_window_location(work_area, (800, 500).into()),
            (320, 135).into()
        );
    }

    #[test]
    fn oversized_windows_are_pinned_to_the_work_area_origin() {
        let work_area = Rectangle::new((80, 50).into(), (1280, 670).into());
        assert_eq!(
            centered_window_location(work_area, (1600, 900).into()),
            work_area.loc
        );
    }

    #[test]
    fn popup_and_override_redirect_locations_stay_inside_the_work_area() {
        let work_area = Rectangle::new((80, 50).into(), (1280, 670).into());
        assert_eq!(
            clamp_window_location(work_area, (-40, -20).into(), (200, 100).into()),
            work_area.loc
        );
        assert_eq!(
            clamp_window_location(work_area, (3000, 2000).into(), (200, 100).into()),
            (1160, 620).into()
        );
        assert_eq!(
            clamp_window_location(work_area, (3000, 2000).into(), (1400, 900).into()),
            work_area.loc
        );
    }

    #[test]
    fn clamping_pointer_location_stays_within_output_geometry() {
        let output_geometry = Rectangle::new((0, 0).into(), (2560, 1080).into());
        let current = (2550.0, 1070.0).into();
        let delta = (50.0, 50.0).into();

        let clamped = clamp_pointer_location(current, delta, output_geometry);
        assert_eq!(clamped, (2559.0, 1079.0).into());
        assert!(output_geometry.contains(clamped.to_i32_round()));
    }

    #[test]
    fn compose_render_elements_places_cursor_in_front_of_space_elements() {
        let cursor_elements = vec!["cursor_part_1", "cursor_part_2"];
        let space_elements = vec!["desktop_background", "app_window"];

        let composed = compose_render_elements(cursor_elements, space_elements);
        assert_eq!(
            composed,
            vec![
                "cursor_part_1",
                "cursor_part_2",
                "desktop_background",
                "app_window"
            ]
        );
        assert_eq!(composed.first(), Some(&"cursor_part_1"));
    }
}
