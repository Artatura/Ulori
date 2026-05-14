use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::TcpStream;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use ulori_agent_runtime::AgentRuntime;
use ulori_compositor::{CompositorState, Rect, SurfaceId};
use ulori_core::AuditLog;
use ulori_file_broker::{FileBroker, FileEntry};

const BLACK: Color = Color(12, 14, 16);
const PANEL: Color = Color(27, 32, 38);
const PANEL_2: Color = Color(38, 45, 52);
const SURFACE: Color = Color(235, 239, 241);
const SURFACE_DARK: Color = Color(22, 28, 34);
const SURFACE_MID: Color = Color(48, 58, 66);
const TEXT: Color = Color(230, 234, 238);
const INK: Color = Color(18, 24, 30);
const MUTED: Color = Color(142, 152, 162);
const ACCENT: Color = Color(44, 180, 133);
const BLUE: Color = Color(74, 132, 198);
const MAGENTA: Color = Color(190, 87, 132);
const WARN: Color = Color(232, 170, 72);
const CURSOR: Color = Color(255, 255, 255);
static NATURAL_SCROLL: AtomicBool = AtomicBool::new(true);

#[derive(Clone, Copy)]
struct Color(u8, u8, u8);

struct Framebuffer {
    backend: DisplayBackend,
    width: usize,
    height: usize,
    stride: usize,
    bpp: usize,
    buffer: Vec<u8>,
}

enum DisplayBackend {
    Fbdev(File),
    Kms(KmsDisplay),
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct InputAbsInfo {
    value: i32,
    minimum: i32,
    maximum: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct DrmModeCardRes {
    fb_id_ptr: u64,
    crtc_id_ptr: u64,
    connector_id_ptr: u64,
    encoder_id_ptr: u64,
    count_fbs: u32,
    count_crtcs: u32,
    count_connectors: u32,
    count_encoders: u32,
    min_width: u32,
    max_width: u32,
    min_height: u32,
    max_height: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct DrmModeModeInfo {
    clock: u32,
    hdisplay: u16,
    hsync_start: u16,
    hsync_end: u16,
    htotal: u16,
    hskew: u16,
    vdisplay: u16,
    vsync_start: u16,
    vsync_end: u16,
    vtotal: u16,
    vscan: u16,
    vrefresh: u32,
    flags: u32,
    mode_type: u32,
    name: [u8; 32],
}

impl Default for DrmModeModeInfo {
    fn default() -> Self {
        Self {
            clock: 0,
            hdisplay: 0,
            hsync_start: 0,
            hsync_end: 0,
            htotal: 0,
            hskew: 0,
            vdisplay: 0,
            vsync_start: 0,
            vsync_end: 0,
            vtotal: 0,
            vscan: 0,
            vrefresh: 0,
            flags: 0,
            mode_type: 0,
            name: [0; 32],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct DrmModeGetConnector {
    encoders_ptr: u64,
    modes_ptr: u64,
    props_ptr: u64,
    prop_values_ptr: u64,
    count_modes: u32,
    count_props: u32,
    count_encoders: u32,
    encoder_id: u32,
    connector_id: u32,
    connector_type: u32,
    connector_type_id: u32,
    connection: u32,
    mm_width: u32,
    mm_height: u32,
    subpixel: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct DrmModeGetEncoder {
    encoder_id: u32,
    encoder_type: u32,
    crtc_id: u32,
    possible_crtcs: u32,
    possible_clones: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct DrmModeCreateDumb {
    height: u32,
    width: u32,
    bpp: u32,
    flags: u32,
    handle: u32,
    pitch: u32,
    size: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct DrmModeMapDumb {
    handle: u32,
    pad: u32,
    offset: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct DrmModeFbCmd {
    fb_id: u32,
    width: u32,
    height: u32,
    pitch: u32,
    bpp: u32,
    depth: u32,
    handle: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct DrmModeCrtc {
    set_connectors_ptr: u64,
    count_connectors: u32,
    crtc_id: u32,
    fb_id: u32,
    x: u32,
    y: u32,
    gamma_size: u32,
    mode_valid: u32,
    mode: DrmModeModeInfo,
}

struct KmsDisplay {
    file: File,
    map: *mut u8,
    map_len: usize,
    width: u32,
    height: u32,
    pitch: u32,
    connector_id: u32,
    crtc_id: u32,
    fb_id: u32,
    mode: DrmModeModeInfo,
}

unsafe extern "C" {
    fn ioctl(fd: i32, request: usize, ...) -> i32;
    fn mmap(
        addr: *mut core::ffi::c_void,
        length: usize,
        prot: i32,
        flags: i32,
        fd: i32,
        offset: i64,
    ) -> *mut core::ffi::c_void;
    fn munmap(addr: *mut core::ffi::c_void, length: usize) -> i32;
}

const PROT_READ: i32 = 0x1;
const PROT_WRITE: i32 = 0x2;
const MAP_SHARED: i32 = 0x01;
const MAP_FAILED: *mut core::ffi::c_void = !0usize as *mut core::ffi::c_void;
const DRM_CONNECTED: u32 = 1;

const DRM_IOCTL_MODE_GETRESOURCES: usize = drm_iowr::<DrmModeCardRes>(0xA0);
const DRM_IOCTL_MODE_SETCRTC: usize = drm_iowr::<DrmModeCrtc>(0xA2);
const DRM_IOCTL_MODE_GETENCODER: usize = drm_iowr::<DrmModeGetEncoder>(0xA6);
const DRM_IOCTL_MODE_GETCONNECTOR: usize = drm_iowr::<DrmModeGetConnector>(0xA7);
const DRM_IOCTL_MODE_ADDFB: usize = drm_iowr::<DrmModeFbCmd>(0xAE);
const DRM_IOCTL_MODE_CREATE_DUMB: usize = drm_iowr::<DrmModeCreateDumb>(0xB2);
const DRM_IOCTL_MODE_MAP_DUMB: usize = drm_iowr::<DrmModeMapDumb>(0xB3);
const EVIOCGRAB: usize = ev_iow::<i32>(0x90);

const fn drm_iowr<T>(nr: usize) -> usize {
    const IOC_WRITE: usize = 1;
    const IOC_READ: usize = 2;
    const IOC_NRBITS: usize = 8;
    const IOC_TYPEBITS: usize = 8;
    const IOC_SIZEBITS: usize = 14;
    const IOC_NRSHIFT: usize = 0;
    const IOC_TYPESHIFT: usize = IOC_NRSHIFT + IOC_NRBITS;
    const IOC_SIZESHIFT: usize = IOC_TYPESHIFT + IOC_TYPEBITS;
    const IOC_DIRSHIFT: usize = IOC_SIZESHIFT + IOC_SIZEBITS;

    ((IOC_READ | IOC_WRITE) << IOC_DIRSHIFT)
        | ((core::mem::size_of::<T>()) << IOC_SIZESHIFT)
        | ((b'd' as usize) << IOC_TYPESHIFT)
        | (nr << IOC_NRSHIFT)
}

const fn ev_iow<T>(nr: usize) -> usize {
    const IOC_WRITE: usize = 1;
    const IOC_NRBITS: usize = 8;
    const IOC_TYPEBITS: usize = 8;
    const IOC_SIZEBITS: usize = 14;
    const IOC_NRSHIFT: usize = 0;
    const IOC_TYPESHIFT: usize = IOC_NRSHIFT + IOC_NRBITS;
    const IOC_SIZESHIFT: usize = IOC_TYPESHIFT + IOC_TYPEBITS;
    const IOC_DIRSHIFT: usize = IOC_SIZESHIFT + IOC_SIZEBITS;

    (IOC_WRITE << IOC_DIRSHIFT)
        | ((core::mem::size_of::<T>()) << IOC_SIZESHIFT)
        | ((b'E' as usize) << IOC_TYPESHIFT)
        | (nr << IOC_NRSHIFT)
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum View {
    Desktop,
    Files,
    Browser,
    Network,
    Agents,
    Audit,
    Input,
    Display,
    Persistence,
    WebEngine,
    Services,
}

struct DesktopState {
    compositor: CompositorState,
    files_surface: SurfaceId,
    file_broker: FileBroker,
    current_path: PathBuf,
    selected_file: Option<String>,
    files_scroll: usize,
    audit_scroll: usize,
    input_scroll: usize,
    display_scroll: usize,
    persistence_scroll: usize,
    web_engine_scroll: usize,
    services_scroll: usize,
    network_scroll: usize,
    browser_scroll: usize,
    browser_url: String,
    browser_address_focused: bool,
    browser_history: Vec<String>,
    browser_history_index: usize,
    browser_bookmarks: Vec<(String, String)>,
    browser_status: String,
    browser_title: String,
    browser_body: Vec<String>,
    browser_source: String,
}

impl Default for DesktopState {
    fn default() -> Self {
        let mut compositor = CompositorState::default();
        let files_surface = compositor.create_surface("Files", Rect::new(260, 150, 520, 360));
        compositor.create_surface("Agent Monitor", Rect::new(680, 230, 280, 230));

        let mut browser_history = load_browser_history();
        let browser_url = browser_history
            .last()
            .cloned()
            .unwrap_or_else(|| "https://example.com/".to_string());
        if browser_history.is_empty() {
            browser_history.push(browser_url.clone());
        }
        let browser_history_index = browser_history.len().saturating_sub(1);

        Self {
            compositor,
            files_surface,
            file_broker: FileBroker::new("/home/ulori/Documents"),
            current_path: PathBuf::from("/home/ulori/Documents"),
            selected_file: None,
            files_scroll: 0,
            audit_scroll: 0,
            input_scroll: 0,
            display_scroll: 0,
            persistence_scroll: 0,
            web_engine_scroll: 0,
            services_scroll: 0,
            network_scroll: 0,
            browser_scroll: 0,
            browser_url,
            browser_address_focused: false,
            browser_history,
            browser_history_index,
            browser_bookmarks: load_browser_bookmarks(),
            browser_status: "Ready".to_string(),
            browser_title: "Ulori Browser".to_string(),
            browser_body: Vec::new(),
            browser_source: String::new(),
        }
    }
}

#[derive(Clone, Copy)]
struct ShellLayout {
    nav_w: usize,
    top_h: usize,
    stage_x: usize,
    stage_y: usize,
    stage_w: usize,
    stage_h: usize,
}

impl ShellLayout {
    fn new(width: usize, height: usize) -> Self {
        let nav_w = 188.min(width / 4).max(150);
        let top_h = 64.min(height / 8).max(54);
        let stage_x = nav_w + 12;
        let stage_y = top_h + 12;
        let stage_w = width.saturating_sub(stage_x + 12).max(1);
        let stage_h = height.saturating_sub(stage_y + 12).max(1);

        Self {
            nav_w,
            top_h,
            stage_x,
            stage_y,
            stage_w,
            stage_h,
        }
    }

    fn content(self) -> (usize, usize, usize, usize) {
        (
            self.stage_x + 16,
            self.stage_y + 24,
            self.stage_w.saturating_sub(32),
            self.stage_h.saturating_sub(48),
        )
    }

    fn nav_hit(self, x: usize, y: usize) -> Option<NavAction> {
        if !(24..self.nav_w.saturating_sub(16)).contains(&x) {
            return None;
        }

        for (index, (_, view)) in NAV_ITEMS.iter().enumerate() {
            let (button_y, button_h) = self.nav_button_rect(index);
            if (button_y..button_y + button_h).contains(&y) {
                return Some(NavAction::View(*view));
            }
        }

        let (grant_y, action_h) = self.action_button_rect(0);
        if (grant_y..grant_y + action_h).contains(&y) {
            return Some(NavAction::Grant);
        }
        let (run_y, action_h) = self.action_button_rect(1);
        if (run_y..run_y + action_h).contains(&y) {
            return Some(NavAction::Run);
        }

        None
    }

    fn file_list_hit(self, x: usize, y: usize) -> Option<usize> {
        let (cx, cy, cw, ch) = self.content();
        let sidebar_w = 188.min(cw / 3).max(132);
        let list_x = cx + sidebar_w + 36;
        let list_y = cy + 166;
        let list_w = cw.saturating_sub(sidebar_w + 64);
        let rows_h = ch.saturating_sub(234);

        if x < list_x || x >= list_x + list_w || y < list_y || y >= list_y + rows_h {
            return None;
        }

        Some((y - list_y) / 42)
    }

    fn files_back_hit(self, x: usize, y: usize) -> bool {
        let (cx, cy, _, _) = self.content();
        (cx + 18..cx + 82).contains(&x) && (cy + 70..cy + 104).contains(&y)
    }

    fn file_action_hit(self, x: usize, y: usize) -> Option<FileAction> {
        let (cx, cy, cw, _) = self.content();
        let sidebar_w = 188.min(cw / 3).max(132);
        let start_x = cx + sidebar_w + 24;
        let buttons = [
            (FileAction::NewFolder, 96usize),
            (FileAction::Rename, 86),
            (FileAction::Copy, 66),
            (FileAction::Move, 66),
            (FileAction::Delete, 82),
            (FileAction::Open, 66),
        ];
        let mut bx = start_x;
        for (action, width) in buttons {
            if (bx..bx + width).contains(&x) && (cy + 70..cy + 104).contains(&y) {
                return Some(action);
            }
            bx += width + 10;
        }
        None
    }

    fn display_probe_hit(self, x: usize, y: usize) -> bool {
        let (cx, cy, _, _) = self.content();
        (cx..cx + 160).contains(&x) && (cy + 62..cy + 98).contains(&y)
    }

    fn browser_fetch_hit(self, x: usize, y: usize) -> bool {
        let (cx, cy, _, _) = self.content();
        (cx + 304..cx + 408).contains(&x) && (cy + 66..cy + 100).contains(&y)
    }

    fn browser_save_hit(self, x: usize, y: usize) -> bool {
        let (cx, cy, _, _) = self.content();
        (cx + 420..cx + 496).contains(&x) && (cy + 66..cy + 100).contains(&y)
    }

    fn browser_mark_hit(self, x: usize, y: usize) -> bool {
        let (cx, cy, _, _) = self.content();
        (cx + 508..cx + 604).contains(&x) && (cy + 66..cy + 100).contains(&y)
    }

    fn browser_home_hit(self, x: usize, y: usize) -> bool {
        let (cx, cy, _, _) = self.content();
        (cx + 24..cx + 112).contains(&x) && (cy + 66..cy + 100).contains(&y)
    }

    fn browser_back_hit(self, x: usize, y: usize) -> bool {
        let (cx, cy, _, _) = self.content();
        (cx + 124..cx + 192).contains(&x) && (cy + 66..cy + 100).contains(&y)
    }

    fn browser_forward_hit(self, x: usize, y: usize) -> bool {
        let (cx, cy, _, _) = self.content();
        (cx + 204..cx + 292).contains(&x) && (cy + 66..cy + 100).contains(&y)
    }

    fn browser_address_hit(self, x: usize, y: usize) -> bool {
        let (cx, cy, cw, _) = self.content();
        (cx + 24..cx + cw.saturating_sub(24)).contains(&x) && (cy + 116..cy + 154).contains(&y)
    }

    fn browser_bookmark_hit(self, x: usize, y: usize, desktop: &DesktopState) -> Option<String> {
        let (cx, cy, _, _) = self.content();
        let mut bx = cx + 24;
        let by = cy + 166;
        for (_, url) in &desktop.browser_bookmarks {
            if (bx..bx + 142).contains(&x) && (by..by + 34).contains(&y) {
                return Some(url.clone());
            }
            bx += 154;
        }
        None
    }

    fn natural_scroll_hit(self, x: usize, y: usize) -> bool {
        let (cx, cy, _, _) = self.content();
        (cx + 24..cx + 244).contains(&x) && (cy + 112..cy + 148).contains(&y)
    }

    fn dock_files_hit(self, x: usize, y: usize) -> bool {
        let dock_w = 240.min(self.stage_w.saturating_sub(80));
        let dock_x = self.stage_x + (self.stage_w.saturating_sub(dock_w)) / 2;
        let dock_y = self.stage_y + self.stage_h.saturating_sub(100);
        (dock_x + 28..dock_x + 106).contains(&x) && (dock_y + 16..dock_y + 64).contains(&y)
    }

    fn action_y(self) -> usize {
        let nav_end = self
            .nav_button_rect(NAV_ITEMS.len().saturating_sub(1))
            .0
            .saturating_add(self.nav_button_h());
        (self.stage_y + self.stage_h.saturating_sub(132)).max(nav_end + 18)
    }

    fn nav_button_rect(self, index: usize) -> (usize, usize) {
        let h = self.nav_button_h();
        let gap = self.nav_gap();
        (self.nav_start_y() + index * (h + gap), h)
    }

    fn action_button_rect(self, index: usize) -> (usize, usize) {
        let h = self.nav_button_h();
        let gap = self.nav_gap();
        (self.action_y() + 34 + index * (h + gap), h)
    }

    fn nav_start_y(self) -> usize {
        if self.stage_h < 610 {
            84
        } else {
            96
        }
    }

    fn nav_button_h(self) -> usize {
        if self.stage_h < 560 {
            28
        } else if self.stage_h < 680 {
            32
        } else {
            40
        }
    }

    fn nav_gap(self) -> usize {
        if self.stage_h < 560 {
            5
        } else if self.stage_h < 680 {
            7
        } else {
            8
        }
    }
}

const NAV_ITEMS: [(&str, View); 11] = [
    ("Desktop", View::Desktop),
    ("Files", View::Files),
    ("Browser", View::Browser),
    ("Network", View::Network),
    ("Agents", View::Agents),
    ("Audit", View::Audit),
    ("Input", View::Input),
    ("Display", View::Display),
    ("Persist", View::Persistence),
    ("Web Engine", View::WebEngine),
    ("Services", View::Services),
];

#[derive(Clone, Copy)]
enum NavAction {
    View(View),
    Grant,
    Run,
}

#[derive(Clone, Copy)]
enum FileAction {
    NewFolder,
    Rename,
    Copy,
    Move,
    Delete,
    Open,
}

fn main() -> io::Result<()> {
    let audit = AuditLog::open("/var/lib/ulori/audit.jsonl")?;
    let runtime = AgentRuntime::new(audit.clone());
    let mut fb = Framebuffer::open("/dev/fb0")?;
    let _raw = RawMode::enter();
    let mut view = View::Desktop;
    let mut desktop = DesktopState::default();
    let mut status = "Ulori graphical shell online".to_string();
    let mut input = InputState::new(fb.width, fb.height);
    let mut diagnostics = InputDiagnostics::scan();
    let mut kms_probe = KmsProbe::default();
    let events = spawn_input_threads();
    let mut needs_draw = true;
    let mut should_exit = false;
    let frame_time = Duration::from_millis(16);
    let mut last_draw = Instant::now() - frame_time;

    while !should_exit {
        let event = match events.recv_timeout(frame_time) {
            Ok(event) => Some(event),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };

        if let Some(event) = event {
            should_exit = process_event(
                event,
                &mut view,
                &mut status,
                &runtime,
                &mut desktop,
                &mut input,
                &mut diagnostics,
                &mut kms_probe,
            )?;
            needs_draw = true;
        }

        for event in events.try_iter().take(512) {
            should_exit = process_event(
                event,
                &mut view,
                &mut status,
                &runtime,
                &mut desktop,
                &mut input,
                &mut diagnostics,
                &mut kms_probe,
            )? || should_exit;
            needs_draw = true;
        }

        if needs_draw && last_draw.elapsed() >= frame_time {
            draw(
                &mut fb,
                view,
                &status,
                &runtime,
                &desktop,
                &audit,
                &input,
                &diagnostics,
                &kms_probe,
            )?;
            last_draw = Instant::now();
            needs_draw = false;
        }
    }

    Ok(())
}

fn process_event(
    event: UiEvent,
    view: &mut View,
    status: &mut String,
    runtime: &AgentRuntime,
    desktop: &mut DesktopState,
    input: &mut InputState,
    diagnostics: &mut InputDiagnostics,
    kms_probe: &mut KmsProbe,
) -> io::Result<bool> {
    match event {
        UiEvent::Key(key) => {
            diagnostics.key_events = diagnostics.key_events.saturating_add(1);
            return handle_key(key, view, status, runtime, desktop, input);
        }
        UiEvent::MouseMove { dx, dy } => {
            diagnostics.mouse_events = diagnostics.mouse_events.saturating_add(1);
            input.move_by(dx, dy);
        }
        UiEvent::MouseAbs {
            x,
            y,
            min_x,
            max_x,
            min_y,
            max_y,
        } => {
            diagnostics.mouse_events = diagnostics.mouse_events.saturating_add(1);
            input.move_abs_x(x, min_x, max_x);
            input.move_abs_y(y, min_y, max_y);
        }
        UiEvent::MouseButton { pressed, code } => {
            diagnostics.mouse_events = diagnostics.mouse_events.saturating_add(1);
            diagnostics.button_events = diagnostics.button_events.saturating_add(1);
            diagnostics.last_button = format!("code={code} pressed={pressed}");
            input.left_down = pressed;
            if pressed && is_primary_button(code) {
                return handle_click(input, view, status, runtime, desktop, kms_probe);
            }
        }
        UiEvent::Tap => {
            diagnostics.mouse_events = diagnostics.mouse_events.saturating_add(1);
            diagnostics.button_events = diagnostics.button_events.saturating_add(1);
            diagnostics.last_button = "touchpad tap".to_string();
            return handle_click(input, view, status, runtime, desktop, kms_probe);
        }
        UiEvent::Scroll { delta } => {
            diagnostics.mouse_events = diagnostics.mouse_events.saturating_add(1);
            apply_scroll(*view, desktop, delta);
        }
        UiEvent::InputSample {
            source,
            event_type,
            code,
            value,
        } => {
            diagnostics.raw_events = diagnostics.raw_events.saturating_add(1);
            diagnostics.last_sample =
                format!("{source} type={event_type} code={code} value={value}");
        }
    }

    Ok(false)
}

fn apply_scroll(view: View, desktop: &mut DesktopState, delta: i32) {
    let target = match view {
        View::Files => &mut desktop.files_scroll,
        View::Audit => &mut desktop.audit_scroll,
        View::Input => &mut desktop.input_scroll,
        View::Display => &mut desktop.display_scroll,
        View::Persistence => &mut desktop.persistence_scroll,
        View::WebEngine => &mut desktop.web_engine_scroll,
        View::Services => &mut desktop.services_scroll,
        View::Network => &mut desktop.network_scroll,
        View::Browser => &mut desktop.browser_scroll,
        _ => return,
    };

    if delta < 0 {
        *target = target.saturating_add(3);
    } else if delta > 0 {
        *target = target.saturating_sub(3);
    }
}

fn handle_key(
    key: u8,
    view: &mut View,
    status: &mut String,
    runtime: &AgentRuntime,
    desktop: &mut DesktopState,
    input: &mut InputState,
) -> io::Result<bool> {
    if matches!(*view, View::Browser) && desktop.browser_address_focused {
        match key {
            b'\r' | b'\n' => {
                desktop.browser_address_focused = false;
                fetch_browser(desktop);
                return Ok(false);
            }
            27 => {
                desktop.browser_address_focused = false;
                return Ok(false);
            }
            8 | 127 => {
                desktop.browser_url.pop();
                return Ok(false);
            }
            b' '..=b'~' => {
                desktop.browser_url.push(key as char);
                return Ok(false);
            }
            _ => {}
        }
    }

    match key {
        b'q' => return Ok(true),
        b'1' => *view = View::Desktop,
        b'2' => *view = View::Files,
        b'3' => {
            *view = View::Browser;
            desktop.browser_address_focused = false;
        }
        b'4' => *view = View::Network,
        b'5' => *view = View::Agents,
        b'6' => *view = View::Audit,
        b'7' => *view = View::Input,
        b'8' => *view = View::Display,
        b'9' => *view = View::Persistence,
        b'0' => *view = View::WebEngine,
        b'w' => input.move_by(0, -14),
        b'a' => input.move_by(-14, 0),
        b's' => input.move_by(0, 14),
        b'd' => input.move_by(14, 0),
        b'f' => input.move_by(14, 0),
        b'g' => {
            let token = runtime.grant_demo_capability("file-manager")?;
            *status = format!("Granted {}", token.id);
            *view = View::Audit;
        }
        b'r' => {
            runtime.run_demo_task("file-manager", "summarize /home/ulori/Documents")?;
            *status = "Ran demo task locally".to_string();
            *view = View::Audit;
        }
        _ => {}
    }

    Ok(false)
}

fn handle_click(
    input: &InputState,
    view: &mut View,
    status: &mut String,
    runtime: &AgentRuntime,
    desktop: &mut DesktopState,
    kms_probe: &mut KmsProbe,
) -> io::Result<bool> {
    let x = input.x;
    let y = input.y;
    let layout = ShellLayout::new(input.max_x + 1, input.max_y + 1);

    if matches!(*view, View::Display) && layout.display_probe_hit(x, y) {
        *status = "Testing DRM/KMS path...".to_string();
        *kms_probe = KmsProbe::run();
        *status = kms_probe.summary.clone();
        return Ok(false);
    }

    if matches!(*view, View::Input) && layout.natural_scroll_hit(x, y) {
        let next = !NATURAL_SCROLL.load(Ordering::Relaxed);
        NATURAL_SCROLL.store(next, Ordering::Relaxed);
        *status = format!("Natural scroll {}", if next { "on" } else { "off" });
        return Ok(false);
    }

    if matches!(*view, View::Browser) {
        if layout.browser_home_hit(x, y) {
            desktop.browser_url = "https://example.com/".to_string();
            desktop.browser_address_focused = false;
            fetch_browser(desktop);
            return Ok(false);
        }

        if layout.browser_back_hit(x, y) {
            browser_go_history(desktop, -1);
            return Ok(false);
        }

        if layout.browser_forward_hit(x, y) {
            browser_go_history(desktop, 1);
            return Ok(false);
        }

        if layout.browser_fetch_hit(x, y) {
            desktop.browser_address_focused = false;
            fetch_browser(desktop);
            return Ok(false);
        }

        if layout.browser_save_hit(x, y) {
            *status = match save_browser_clip(desktop) {
                Ok(path) => format!("Saved {}", display_path(&path)),
                Err(error) => format!("Save failed: {error}"),
            };
            return Ok(false);
        }

        if layout.browser_mark_hit(x, y) {
            *status = match add_browser_bookmark(desktop) {
                Ok(()) => "Bookmarked current page".to_string(),
                Err(error) => format!("Bookmark failed: {error}"),
            };
            return Ok(false);
        }

        if layout.browser_address_hit(x, y) {
            desktop.browser_address_focused = true;
            *status = "Browser address focused".to_string();
            return Ok(false);
        }

        if let Some(url) = layout.browser_bookmark_hit(x, y, desktop) {
            desktop.browser_url = url.to_string();
            desktop.browser_address_focused = false;
            fetch_browser(desktop);
            return Ok(false);
        }

        desktop.browser_address_focused = false;
    }

    if matches!(*view, View::Files) && layout.files_back_hit(x, y) {
        if let Some(parent) = desktop
            .file_broker
            .parent_within_root(&desktop.current_path)
        {
            desktop.current_path = parent;
            desktop.files_scroll = 0;
            desktop.selected_file = None;
            *status = format!("Opened {}", display_path(&desktop.current_path));
        }
        return Ok(false);
    }

    if matches!(*view, View::Files) {
        if let Some(action) = layout.file_action_hit(x, y) {
            *status = handle_file_action(desktop, action);
            return Ok(false);
        }
    }

    if matches!(*view, View::Files) {
        if let Some(row) = layout.file_list_hit(x, y) {
            let index = desktop.files_scroll.saturating_add(row);
            if let Some(entry) =
                read_file_entries(&desktop.file_broker, &desktop.current_path).get(index)
            {
                let path = desktop.current_path.join(&entry.name);
                desktop.selected_file = Some(entry.name.clone());
                if entry.is_dir {
                    desktop.current_path = path;
                    desktop.files_scroll = 0;
                    desktop.selected_file = None;
                    *status = format!("Opened {}", display_path(&desktop.current_path));
                } else {
                    *status = format!("Selected {}", entry.name);
                }
            }
            return Ok(false);
        }
    }

    if let Some(action) = layout.nav_hit(x, y) {
        match action {
            NavAction::View(next) => {
                *view = next;
                desktop.browser_address_focused = false;
            }
            NavAction::Grant => {
                let token = runtime.grant_demo_capability("file-manager")?;
                *status = format!("Granted {}", token.id);
                *view = View::Audit;
            }
            NavAction::Run => {
                runtime.run_demo_task("file-manager", "summarize /home/ulori/Documents")?;
                *status = "Ran demo task locally".to_string();
                *view = View::Audit;
            }
        }
        return Ok(false);
    }

    if matches!(*view, View::Desktop) {
        if layout.dock_files_hit(x, y) || desktop_icon_hit(layout, x, y, 0) {
            *view = View::Files;
            let _ = desktop.compositor.raise(desktop.files_surface);
            *status = "Opened Files".to_string();
            return Ok(false);
        }

        if desktop_icon_hit(layout, x, y, 1) {
            *view = View::Browser;
            *status = "Opened Browser".to_string();
            return Ok(false);
        }

        if desktop_icon_hit(layout, x, y, 2) {
            *view = View::Network;
            *status = "Opened Network".to_string();
            return Ok(false);
        }

        if desktop_icon_hit(layout, x, y, 3) {
            *view = View::Agents;
            *status = "Opened Agents".to_string();
            return Ok(false);
        }
    }

    Ok(false)
}

fn handle_file_action(desktop: &mut DesktopState, action: FileAction) -> String {
    match action {
        FileAction::NewFolder => {
            let name = unique_child_name(&desktop.current_path, "New Folder", "");
            match desktop.file_broker.create_dir(&desktop.current_path, &name) {
                Ok(path) => {
                    desktop.selected_file = path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .map(ToOwned::to_owned);
                    format!("Created {}", display_path(&path))
                }
                Err(error) => format!("Create folder failed: {error}"),
            }
        }
        FileAction::Rename => {
            let Some(path) = selected_path(desktop) else {
                return "Select a file first".to_string();
            };
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                return "Selected path has no name".to_string();
            };
            let renamed = unique_child_name(&desktop.current_path, &format!("renamed-{name}"), "");
            match desktop.file_broker.rename(&path, &renamed) {
                Ok(path) => {
                    desktop.selected_file = path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .map(ToOwned::to_owned);
                    format!("Renamed to {}", display_path(&path))
                }
                Err(error) => format!("Rename failed: {error}"),
            }
        }
        FileAction::Copy => {
            let Some(path) = selected_path(desktop) else {
                return "Select a file first".to_string();
            };
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                return "Selected path has no name".to_string();
            };
            let copy_name =
                unique_child_name(&desktop.current_path, &format!("Copy of {name}"), "");
            match desktop
                .file_broker
                .copy_to(&path, &desktop.current_path, &copy_name)
            {
                Ok(path) => format!("Copied to {}", display_path(&path)),
                Err(error) => format!("Copy failed: {error}"),
            }
        }
        FileAction::Move => {
            let Some(path) = selected_path(desktop) else {
                return "Select a file first".to_string();
            };
            let target_dir = Path::new("/home/ulori/Documents/agent-workspace");
            if let Err(error) = fs::create_dir_all(target_dir) {
                return format!("Move target failed: {error}");
            }
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                return "Selected path has no name".to_string();
            };
            let target_name = unique_child_name(target_dir, name, "");
            match desktop.file_broker.move_to(&path, target_dir, &target_name) {
                Ok(path) => {
                    desktop.selected_file = None;
                    format!("Moved to {}", display_path(&path))
                }
                Err(error) => format!("Move failed: {error}"),
            }
        }
        FileAction::Delete => {
            let Some(path) = selected_path(desktop) else {
                return "Select a file first".to_string();
            };
            match desktop.file_broker.delete(&path) {
                Ok(()) => {
                    desktop.selected_file = None;
                    "Deleted selection".to_string()
                }
                Err(error) => format!("Delete failed: {error}"),
            }
        }
        FileAction::Open => {
            let Some(path) = selected_path(desktop) else {
                return "Select a file first".to_string();
            };
            if path.is_dir() {
                desktop.current_path = path;
                desktop.files_scroll = 0;
                desktop.selected_file = None;
                format!("Opened {}", display_path(&desktop.current_path))
            } else {
                match desktop.file_broker.read_text_preview(&path, 64 * 1024) {
                    Ok(Some(_)) => format!("Previewing {}", display_path(&path)),
                    Ok(None) => "No preview for this file type/size yet".to_string(),
                    Err(error) => format!("Open failed: {error}"),
                }
            }
        }
    }
}

impl Framebuffer {
    fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let _ = fs::write("/var/lib/ulori/display-init.log", "Ulori display init\n");

        if kms_enabled() && Path::new("/dev/dri/card0").exists() {
            match KmsDisplay::open("/dev/dri/card0") {
                Ok(kms) => {
                    let width = kms.width as usize;
                    let height = kms.height as usize;
                    let stride = kms.pitch as usize;
                    let bpp = 32;
                    let buffer = vec![0; stride * height];
                    append_display_log("drm/kms selected");

                    return Ok(Self {
                        backend: DisplayBackend::Kms(kms),
                        width,
                        height,
                        stride,
                        bpp,
                        buffer,
                    });
                }
                Err(error) => append_display_log(&format!("drm/kms failed: {error}")),
            }
        } else if !kms_enabled() {
            append_display_log("drm/kms skipped: ulori.fbdev=1 present");
        } else {
            append_display_log("/dev/dri/card0 missing");
        }

        let file = OpenOptions::new().read(true).write(true).open(path)?;
        let (width, height) = read_virtual_size().unwrap_or((1024, 768));
        let bpp = read_usize("/sys/class/graphics/fb0/bits_per_pixel").unwrap_or(32);
        let stride = read_usize("/sys/class/graphics/fb0/stride").unwrap_or(width * (bpp / 8));
        let buffer = vec![0; stride * height];

        Ok(Self {
            backend: DisplayBackend::Fbdev(file),
            width,
            height,
            stride,
            bpp,
            buffer,
        })
    }

    fn clear(&mut self, color: Color) {
        self.rect(0, 0, self.width, self.height, color);
    }

    fn rect(&mut self, x: usize, y: usize, w: usize, h: usize, color: Color) {
        let max_x = (x + w).min(self.width);
        let max_y = (y + h).min(self.height);

        for py in y.min(self.height)..max_y {
            for px in x.min(self.width)..max_x {
                self.pixel(px, py, color);
            }
        }
    }

    fn pixel(&mut self, x: usize, y: usize, color: Color) {
        let bytes = self.bpp / 8;
        if bytes < 2 {
            return;
        }

        let offset = y * self.stride + x * bytes;
        if offset + bytes > self.buffer.len() {
            return;
        }

        match self.bpp {
            16 => {
                let r = (color.0 as u16 >> 3) & 0x1f;
                let g = (color.1 as u16 >> 2) & 0x3f;
                let b = (color.2 as u16 >> 3) & 0x1f;
                let value = (r << 11) | (g << 5) | b;
                self.buffer[offset] = value as u8;
                self.buffer[offset + 1] = (value >> 8) as u8;
            }
            24 | 32 => {
                self.buffer[offset] = color.2;
                self.buffer[offset + 1] = color.1;
                self.buffer[offset + 2] = color.0;
                if bytes == 4 {
                    self.buffer[offset + 3] = 0;
                }
            }
            _ => {}
        }
    }

    fn text(&mut self, mut x: usize, y: usize, text: &str, color: Color, scale: usize) {
        for ch in text.chars() {
            if ch == '\n' {
                x = 0;
                continue;
            }

            self.glyph(x, y, ch, color, scale.max(1));
            x += 6 * scale.max(1);
        }
    }

    fn glyph(&mut self, x: usize, y: usize, ch: char, color: Color, scale: usize) {
        let glyph = glyph(ch);
        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..5 {
                if bits & (1 << (4 - col)) != 0 {
                    self.rect(x + col * scale, y + row * scale, scale, scale, color);
                }
            }
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match &mut self.backend {
            DisplayBackend::Fbdev(file) => {
                file.seek(SeekFrom::Start(0))?;
                file.write_all(&self.buffer)?;
                file.flush()
            }
            DisplayBackend::Kms(kms) => kms.flush(&self.buffer),
        }
    }

    fn backend_name(&self) -> &'static str {
        match self.backend {
            DisplayBackend::Fbdev(_) => "fbdev",
            DisplayBackend::Kms(_) => "drm/kms",
        }
    }
}

impl KmsDisplay {
    fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::open_inner(path, true)
    }

    fn probe(path: impl AsRef<Path>) -> io::Result<()> {
        let _ = Self::open_inner(path, false)?;
        Ok(())
    }

    fn open_inner(path: impl AsRef<Path>, set_crtc: bool) -> io::Result<Self> {
        append_display_log("kms: open card");
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|error| step_error("open card", error))?;
        let fd = file.as_raw_fd();

        append_display_log("kms: get resources count");
        let mut resources = DrmModeCardRes::default();
        drm_ioctl(fd, DRM_IOCTL_MODE_GETRESOURCES, &mut resources)
            .map_err(|error| step_error("get resources count", error))?;
        append_display_log(&format!(
            "kms: resources connectors={} crtcs={} encoders={}",
            resources.count_connectors, resources.count_crtcs, resources.count_encoders
        ));

        if resources.count_connectors == 0 || resources.count_crtcs == 0 {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "DRM device has no connectors or CRTCs",
            ));
        }

        let mut fbs = vec![0_u32; resources.count_fbs as usize];
        let mut connectors = vec![0_u32; resources.count_connectors as usize];
        let mut crtcs = vec![0_u32; resources.count_crtcs as usize];
        let mut encoders = vec![0_u32; resources.count_encoders as usize];
        resources.fb_id_ptr = fbs.as_mut_ptr() as u64;
        resources.connector_id_ptr = connectors.as_mut_ptr() as u64;
        resources.crtc_id_ptr = crtcs.as_mut_ptr() as u64;
        resources.encoder_id_ptr = encoders.as_mut_ptr() as u64;
        append_display_log("kms: get resource ids");
        drm_ioctl(fd, DRM_IOCTL_MODE_GETRESOURCES, &mut resources)
            .map_err(|error| step_error("get resource ids", error))?;

        let (connector, mode, encoder) = find_connected_output(fd, &connectors)?;
        let crtc_id = if encoder.crtc_id != 0 {
            encoder.crtc_id
        } else {
            *crtcs
                .first()
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no CRTC"))?
        };

        let width = mode.hdisplay as u32;
        let height = mode.vdisplay as u32;
        append_display_log(&format!(
            "kms: selected connector={} crtc={} mode={}x{}",
            connector.connector_id, crtc_id, width, height
        ));
        let mut dumb = DrmModeCreateDumb {
            width,
            height,
            bpp: 32,
            ..Default::default()
        };
        append_display_log("kms: create dumb buffer");
        drm_ioctl(fd, DRM_IOCTL_MODE_CREATE_DUMB, &mut dumb)
            .map_err(|error| step_error("create dumb buffer", error))?;
        append_display_log(&format!(
            "kms: dumb pitch={} size={}",
            dumb.pitch, dumb.size
        ));

        let mut fb = DrmModeFbCmd {
            width,
            height,
            pitch: dumb.pitch,
            bpp: 32,
            depth: 24,
            handle: dumb.handle,
            ..Default::default()
        };
        append_display_log("kms: add framebuffer");
        drm_ioctl(fd, DRM_IOCTL_MODE_ADDFB, &mut fb)
            .map_err(|error| step_error("add framebuffer", error))?;

        let mut map = DrmModeMapDumb {
            handle: dumb.handle,
            ..Default::default()
        };
        append_display_log("kms: map dumb buffer");
        drm_ioctl(fd, DRM_IOCTL_MODE_MAP_DUMB, &mut map)
            .map_err(|error| step_error("map dumb buffer", error))?;

        append_display_log("kms: mmap buffer");
        let mapped = unsafe {
            mmap(
                core::ptr::null_mut(),
                dumb.size as usize,
                PROT_READ | PROT_WRITE,
                MAP_SHARED,
                fd,
                map.offset as i64,
            )
        };

        if mapped == MAP_FAILED {
            return Err(step_error("mmap buffer", io::Error::last_os_error()));
        }

        paint_kms_initial_frame(
            mapped as *mut u8,
            dumb.size as usize,
            width,
            height,
            dumb.pitch,
        );
        append_display_log("kms: prepainted neutral frame");

        let mut connector_id = connector.connector_id;
        let mut crtc = DrmModeCrtc {
            set_connectors_ptr: (&mut connector_id as *mut u32) as u64,
            count_connectors: 1,
            crtc_id,
            fb_id: fb.fb_id,
            x: 0,
            y: 0,
            mode_valid: 1,
            mode,
            ..Default::default()
        };
        if set_crtc {
            append_display_log("kms: set crtc");
            drm_ioctl(fd, DRM_IOCTL_MODE_SETCRTC, &mut crtc)
                .map_err(|error| step_error("set crtc", error))?;
        } else {
            append_display_log("kms: probe skipped set crtc");
        }

        Ok(Self {
            file,
            map: mapped as *mut u8,
            map_len: dumb.size as usize,
            width,
            height,
            pitch: dumb.pitch,
            connector_id: connector.connector_id,
            crtc_id,
            fb_id: fb.fb_id,
            mode,
        })
    }

    fn flush(&mut self, buffer: &[u8]) -> io::Result<()> {
        let len = buffer.len().min(self.map_len);
        unsafe {
            core::ptr::copy_nonoverlapping(buffer.as_ptr(), self.map, len);
        }

        self.present()
    }

    fn present(&mut self) -> io::Result<()> {
        let mut connector_id = self.connector_id;
        let mut crtc = DrmModeCrtc {
            set_connectors_ptr: (&mut connector_id as *mut u32) as u64,
            count_connectors: 1,
            crtc_id: self.crtc_id,
            fb_id: self.fb_id,
            x: 0,
            y: 0,
            mode_valid: 1,
            mode: self.mode,
            ..Default::default()
        };

        drm_ioctl(self.file.as_raw_fd(), DRM_IOCTL_MODE_SETCRTC, &mut crtc)
            .map_err(|error| step_error("present set crtc", error))
    }
}

impl Drop for KmsDisplay {
    fn drop(&mut self) {
        let _ = self.file.as_raw_fd();
        unsafe {
            let _ = munmap(self.map as *mut core::ffi::c_void, self.map_len);
        }
    }
}

fn find_connected_output(
    fd: i32,
    connectors: &[u32],
) -> io::Result<(DrmModeGetConnector, DrmModeModeInfo, DrmModeGetEncoder)> {
    for connector_id in connectors {
        append_display_log(&format!("kms: inspect connector {connector_id}"));
        let mut connector = DrmModeGetConnector {
            connector_id: *connector_id,
            ..Default::default()
        };
        drm_ioctl(fd, DRM_IOCTL_MODE_GETCONNECTOR, &mut connector)
            .map_err(|error| step_error("get connector count", error))?;
        append_display_log(&format!(
            "kms: connector={} connection={} modes={} encoders={}",
            connector.connector_id,
            connector.connection,
            connector.count_modes,
            connector.count_encoders
        ));

        if connector.connection != DRM_CONNECTED || connector.count_modes == 0 {
            continue;
        }

        let mut modes = vec![DrmModeModeInfo::default(); connector.count_modes as usize];
        let mut encoders = vec![0_u32; connector.count_encoders as usize];
        let mut props = vec![0_u32; connector.count_props as usize];
        let mut prop_values = vec![0_u64; connector.count_props as usize];
        connector.modes_ptr = modes.as_mut_ptr() as u64;
        connector.encoders_ptr = encoders.as_mut_ptr() as u64;
        connector.props_ptr = props.as_mut_ptr() as u64;
        connector.prop_values_ptr = prop_values.as_mut_ptr() as u64;
        drm_ioctl(fd, DRM_IOCTL_MODE_GETCONNECTOR, &mut connector)
            .map_err(|error| step_error("get connector data", error))?;

        let mode = modes
            .first()
            .copied()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "connector has no modes"))?;
        let encoder_id = if connector.encoder_id != 0 {
            connector.encoder_id
        } else {
            *encoders.first().ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "connector has no encoder")
            })?
        };
        let mut encoder = DrmModeGetEncoder {
            encoder_id,
            ..Default::default()
        };
        append_display_log(&format!("kms: get encoder {encoder_id}"));
        drm_ioctl(fd, DRM_IOCTL_MODE_GETENCODER, &mut encoder)
            .map_err(|error| step_error("get encoder", error))?;

        return Ok((connector, mode, encoder));
    }

    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "no connected DRM output",
    ))
}

fn append_display_log(message: &str) {
    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open("/var/lib/ulori/display-init.log")
    {
        let _ = writeln!(file, "{message}");
    }
}

fn step_error(step: &str, error: io::Error) -> io::Error {
    append_display_log(&format!("kms: {step} failed: {error}"));
    io::Error::new(error.kind(), format!("{step}: {error}"))
}

fn drm_ioctl<T>(fd: i32, request: usize, value: &mut T) -> io::Result<()> {
    let result = unsafe { ioctl(fd, request, value as *mut T) };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn paint_kms_initial_frame(map: *mut u8, len: usize, width: u32, height: u32, pitch: u32) {
    let width = width as usize;
    let height = height as usize;
    let pitch = pitch as usize;

    for y in 0..height {
        for x in 0..width {
            let offset = y.saturating_mul(pitch).saturating_add(x.saturating_mul(4));
            if offset + 3 >= len {
                continue;
            }

            let shade = ((y * 18) / height.max(1)) as u8;
            let accent = x < 6 || y < 6;
            let (r, g, b) = if accent {
                (44, 180, 133)
            } else {
                (12 + shade, 14 + shade, 16 + shade)
            };

            unsafe {
                *map.add(offset) = b;
                *map.add(offset + 1) = g;
                *map.add(offset + 2) = r;
                *map.add(offset + 3) = 0;
            }
        }
    }
}

fn draw(
    fb: &mut Framebuffer,
    view: View,
    status: &str,
    runtime: &AgentRuntime,
    desktop: &DesktopState,
    audit: &AuditLog,
    input: &InputState,
    diagnostics: &InputDiagnostics,
    kms_probe: &KmsProbe,
) -> io::Result<()> {
    fb.clear(BLACK);
    let backend = fb.backend_name().to_string();
    let layout = ShellLayout::new(fb.width, fb.height);
    draw_shell_chrome(fb, layout, view, status, &backend);

    match view {
        View::Desktop => draw_desktop(fb, layout, desktop, runtime),
        View::Files => draw_file_manager(fb, layout, desktop),
        View::Browser => draw_browser(fb, layout, desktop),
        View::Network => draw_network(fb, layout, desktop),
        View::Agents => draw_agents(fb, layout, runtime),
        View::Audit => draw_audit(fb, layout, desktop, audit),
        View::Input => draw_input(fb, layout, desktop, input, diagnostics),
        View::Display => draw_display(fb, layout, desktop, kms_probe),
        View::Persistence => draw_persistence(fb, layout, desktop),
        View::WebEngine => draw_web_engine(fb, layout, desktop),
        View::Services => draw_services(fb, layout, desktop),
    }

    draw_cursor(fb, input);
    fb.flush()
}

fn draw_desktop(
    fb: &mut Framebuffer,
    layout: ShellLayout,
    _desktop: &DesktopState,
    _runtime: &AgentRuntime,
) {
    draw_stage(fb, layout);
    let (cx, cy, cw, _) = layout.content();
    fb.text(cx, cy, "Desktop", TEXT, 4);
    fb.text(
        cx + 4,
        cy + 48,
        "App launch surface. Real windows come after compositor integration.",
        MUTED,
        2,
    );

    let gap = 118.min(cw / 4).max(92);
    let start_x = cx + 24;
    let start_y = cy + 110;
    desktop_icon(fb, start_x, start_y, "Files", ACCENT, IconKind::Files);
    desktop_icon(
        fb,
        start_x + gap,
        start_y,
        "Browser",
        BLUE,
        IconKind::Browser,
    );
    desktop_icon(
        fb,
        start_x + gap * 2,
        start_y,
        "Network",
        MAGENTA,
        IconKind::Network,
    );
    desktop_icon(
        fb,
        start_x + gap * 3,
        start_y,
        "Agents",
        WARN,
        IconKind::Agents,
    );

    draw_dock(fb, layout);
}

fn draw_stage(fb: &mut Framebuffer, layout: ShellLayout) {
    fb.rect(
        layout.stage_x,
        layout.stage_y,
        layout.stage_w,
        layout.stage_h,
        Color(15, 19, 24),
    );
    fb.rect(
        layout.stage_x,
        layout.stage_y,
        layout.stage_w,
        2,
        Color(58, 70, 78),
    );
    fb.rect(
        layout.stage_x,
        layout.stage_y + layout.stage_h.saturating_sub(2),
        layout.stage_w,
        2,
        Color(58, 70, 78),
    );
}

fn draw_dock(fb: &mut Framebuffer, layout: ShellLayout) {
    let dock_w = 240.min(layout.stage_w.saturating_sub(80));
    let x = layout.stage_x + (layout.stage_w.saturating_sub(dock_w)) / 2;
    let y = layout.stage_y + layout.stage_h.saturating_sub(100);
    fb.rect(x, y, dock_w, 84, Color(24, 30, 36));
    fb.rect(
        x + 2,
        y + 2,
        dock_w.saturating_sub(4),
        2,
        Color(80, 94, 104),
    );
    dock_icon(fb, x + 28, y + 16, "Files", ACCENT);
    dock_icon(fb, x + 120, y + 16, "Agents", BLUE);
}

fn dock_icon(fb: &mut Framebuffer, x: usize, y: usize, label: &str, color: Color) {
    fb.rect(x, y, 48, 48, color);
    fb.rect(x + 10, y + 12, 28, 4, SURFACE);
    fb.rect(x + 10, y + 22, 28, 4, SURFACE);
    fb.rect(x + 10, y + 32, 20, 4, SURFACE);
    fb.text(x + 58, y + 18, label, TEXT, 1);
}

#[derive(Clone, Copy)]
enum IconKind {
    Files,
    Browser,
    Network,
    Agents,
}

fn desktop_icon(
    fb: &mut Framebuffer,
    x: usize,
    y: usize,
    label: &str,
    color: Color,
    kind: IconKind,
) {
    fb.rect(x, y, 72, 72, SURFACE_DARK);
    fb.rect(x, y, 72, 2, SURFACE_MID);
    fb.rect(x + 10, y + 10, 52, 52, color);
    match kind {
        IconKind::Files => {
            fb.rect(x + 22, y + 28, 28, 4, SURFACE);
            fb.rect(x + 22, y + 38, 28, 4, SURFACE);
        }
        IconKind::Browser => {
            fb.rect(x + 24, y + 24, 24, 24, SURFACE);
            fb.rect(x + 30, y + 30, 12, 12, color);
        }
        IconKind::Network => {
            fb.rect(x + 22, y + 42, 28, 5, SURFACE);
            fb.rect(x + 28, y + 32, 16, 5, SURFACE);
            fb.rect(x + 34, y + 22, 5, 5, SURFACE);
        }
        IconKind::Agents => {
            fb.rect(x + 25, y + 22, 22, 22, SURFACE);
            fb.rect(x + 20, y + 46, 32, 5, SURFACE);
        }
    }
    fb.text(x, y + 84, label, TEXT, 1);
}

fn draw_file_manager(fb: &mut Framebuffer, layout: ShellLayout, desktop: &DesktopState) {
    draw_stage(fb, layout);
    let (cx, cy, cw, ch) = layout.content();
    let sidebar_w = 188.min(cw / 3).max(132);
    let list_x = cx + sidebar_w + 36;
    let list_w = cw.saturating_sub(sidebar_w + 64);
    let header_h = 48;
    let actions_y = cy + 70;
    let header_y = cy + 114;
    let row_y = cy + 166;
    let visible_rows = ch.saturating_sub(234) / 42;

    fb.rect(cx, cy, cw, ch, SURFACE);
    fb.rect(cx, cy, cw, header_h, Color(24, 31, 38));
    fb.text(cx + 24, cy + 14, "Files", TEXT, 3);
    fb.text(
        cx + 138,
        cy + 22,
        &clip(&display_path(&desktop.current_path), 56),
        Color(184, 196, 204),
        2,
    );

    fb.rect(
        cx,
        cy + header_h,
        sidebar_w,
        ch.saturating_sub(header_h),
        Color(33, 41, 49),
    );
    toolbar_button(fb, cx + 18, actions_y, 64, "Back", false);
    let mut tx = list_x - 12;
    for (label, width) in [
        ("New Folder", 96usize),
        ("Rename", 86),
        ("Copy", 66),
        ("Move", 66),
        ("Delete", 82),
        ("Open", 66),
    ] {
        toolbar_button(fb, tx, actions_y, width, label, false);
        tx += width + 10;
    }
    sidebar_item(fb, cx + 24, cy + 124, "Documents", true);
    sidebar_item(fb, cx + 24, cy + 170, "Agents", false);
    sidebar_item(fb, cx + 24, cy + 216, "Audit Vault", false);
    sidebar_item(fb, cx + 24, cy + 262, "System", false);
    fb.text(cx + 24, cy + 326, "Preview", MUTED, 1);
    if let Some(preview) = selected_file_preview(desktop) {
        let mut py = cy + 354;
        for line in preview.lines().take(6) {
            fb.text(cx + 24, py, &clip(line, sidebar_w / 8), TEXT, 1);
            py += 22;
        }
    } else {
        fb.text(
            cx + 24,
            cy + 354,
            "Select a text file",
            Color(158, 170, 178),
            1,
        );
    }

    fb.rect(list_x - 12, header_y, list_w + 24, 40, Color(224, 230, 233));
    fb.text(list_x, header_y + 14, "Name", Color(70, 82, 92), 2);
    fb.text(
        list_x + list_w.saturating_sub(172),
        header_y + 14,
        "Type",
        Color(70, 82, 92),
        2,
    );
    fb.text(
        list_x + list_w.saturating_sub(70),
        header_y + 14,
        "Size",
        Color(70, 82, 92),
        2,
    );

    let entries = read_file_entries(&desktop.file_broker, &desktop.current_path);
    let mut y = row_y;
    for entry in entries.iter().skip(desktop.files_scroll).take(visible_rows) {
        let selected = desktop
            .selected_file
            .as_ref()
            .is_some_and(|name| name == &entry.name);
        file_row(fb, list_x, y, list_w, entry, selected);
        y += 42;
    }

    if entries.is_empty() {
        fb.text(list_x, row_y, "No files yet", Color(70, 82, 92), 2);
    }

    fb.rect(
        list_x - 12,
        cy + ch.saturating_sub(44),
        list_w + 24,
        38,
        Color(33, 41, 49),
    );
    let selected = desktop
        .selected_file
        .as_deref()
        .unwrap_or("nothing selected");
    let scroll_label = if entries.len() > visible_rows {
        format!(
            "{}  |  {}/{}",
            selected,
            desktop.files_scroll + 1,
            entries.len()
        )
    } else {
        selected.to_string()
    };
    fb.text(
        list_x,
        cy + ch.saturating_sub(30),
        &clip(&scroll_label, 58),
        TEXT,
        2,
    );
}

fn sidebar_item(fb: &mut Framebuffer, x: usize, y: usize, label: &str, active: bool) {
    if active {
        fb.rect(x - 14, y - 10, 174, 34, ACCENT);
    }
    fb.text(x, y, label, if active { BLACK } else { TEXT }, 2);
}

fn file_row(fb: &mut Framebuffer, x: usize, y: usize, w: usize, entry: &FileEntry, selected: bool) {
    let fill = if selected {
        Color(188, 222, 213)
    } else {
        Color(244, 247, 248)
    };
    fb.rect(x, y, w, 34, fill);
    fb.rect(x, y + 33, w, 1, Color(203, 211, 216));
    fb.rect(
        x + 12,
        y + 8,
        18,
        18,
        if entry.is_dir { ACCENT } else { BLUE },
    );
    fb.text(x + 42, y + 10, &clip(&entry.name, 36), INK, 1);
    fb.text(
        x + w.saturating_sub(210),
        y + 10,
        entry.kind(),
        Color(70, 82, 92),
        1,
    );
    fb.text(
        x + w.saturating_sub(92),
        y + 10,
        &entry.size_label(),
        Color(70, 82, 92),
        1,
    );
}

fn desktop_icon_hit(layout: ShellLayout, x: usize, y: usize, index: usize) -> bool {
    let (cx, cy, cw, _) = layout.content();
    let gap = 118.min(cw / 4).max(92);
    let icon_x = cx + 24 + gap * index;
    let icon_y = cy + 110;
    (icon_x..icon_x + 92).contains(&x) && (icon_y..icon_y + 104).contains(&y)
}

fn draw_shell_chrome(
    fb: &mut Framebuffer,
    layout: ShellLayout,
    view: View,
    status: &str,
    backend: &str,
) {
    fb.rect(0, 0, fb.width, fb.height, BLACK);
    fb.rect(0, 0, layout.nav_w, fb.height, Color(18, 23, 28));
    fb.rect(layout.nav_w, 0, 2, fb.height, Color(52, 63, 70));
    fb.rect(
        layout.nav_w + 2,
        0,
        fb.width.saturating_sub(layout.nav_w + 2),
        layout.top_h,
        Color(14, 18, 22),
    );
    fb.rect(
        layout.nav_w + 2,
        layout.top_h,
        fb.width.saturating_sub(layout.nav_w + 2),
        2,
        ACCENT,
    );

    fb.text(24, 26, "ULORI", TEXT, 3);
    fb.text(24, 62, "developer desktop", MUTED, 1);
    fb.text(layout.stage_x + 20, 24, &clip(status, 52), WARN, 2);
    fb.text(
        fb.width.saturating_sub(210),
        24,
        &format!("renderer {}", backend),
        Color(168, 180, 188),
        1,
    );

    let button_h = layout.nav_button_h();
    for (index, (label, item_view)) in NAV_ITEMS.iter().enumerate() {
        let (button_y, _) = layout.nav_button_rect(index);
        nav_button(fb, 24, button_y, button_h, label, view == *item_view);
    }

    let actions_y = layout.action_y();
    if actions_y + 88 < fb.height.saturating_sub(12) {
        fb.text(24, actions_y, "Actions", MUTED, 1);
        let (grant_y, grant_h) = layout.action_button_rect(0);
        let (run_y, run_h) = layout.action_button_rect(1);
        nav_button(fb, 24, grant_y, grant_h, "Grant token", false);
        nav_button(fb, 24, run_y, run_h, "Run task", false);
    }
}

fn nav_button(fb: &mut Framebuffer, x: usize, y: usize, h: usize, label: &str, active: bool) {
    let fill = if active { ACCENT } else { Color(28, 35, 42) };
    let text = if active { BLACK } else { TEXT };
    fb.rect(x, y, 148, h, fill);
    fb.rect(x, y, 4, h, if active { TEXT } else { Color(62, 74, 82) });
    let text_scale = if h < 32 { 1 } else { 2 };
    let text_y = y + h.saturating_sub(14 * text_scale) / 2;
    fb.text(x + 18, text_y, label, text, text_scale);
}

fn draw_agents(fb: &mut Framebuffer, layout: ShellLayout, runtime: &AgentRuntime) {
    draw_stage(fb, layout);
    let (cx, cy, cw, _) = layout.content();
    fb.text(cx, cy, "Agents", TEXT, 4);
    let mut y = cy + 60;
    for agent in runtime.agents() {
        card(fb, cx, y, cw, 104, &agent.name);
        fb.text(cx + 24, y + 46, &agent.id, ACCENT, 2);
        fb.text(cx + 24, y + 74, &clip(&agent.purpose, cw / 12), TEXT, 2);
        y += 136;
    }
}

fn draw_audit(fb: &mut Framebuffer, layout: ShellLayout, desktop: &DesktopState, audit: &AuditLog) {
    draw_stage(fb, layout);
    let (cx, cy, cw, ch) = layout.content();
    card(fb, cx, cy, cw, ch, "Audit log");
    let mut y = cy + 52;
    let rows = ch.saturating_sub(70) / 28;

    if let Ok(lines) = audit.recent_lines(64) {
        for line in lines.into_iter().skip(desktop.audit_scroll).take(rows) {
            fb.text(cx + 24, y, &clip(&line, cw / 8), TEXT, 1);
            y += 28;
        }
    }
}

fn draw_input(
    fb: &mut Framebuffer,
    layout: ShellLayout,
    desktop: &DesktopState,
    input: &InputState,
    diagnostics: &InputDiagnostics,
) {
    draw_stage(fb, layout);
    let (cx, cy, cw, ch) = layout.content();
    card(fb, cx, cy, cw, ch, "Input diagnostics");
    let lines = input_lines(input, diagnostics);
    toolbar_button(
        fb,
        cx + 24,
        cy + 112,
        220,
        if NATURAL_SCROLL.load(Ordering::Relaxed) {
            "Natural scroll: on"
        } else {
            "Natural scroll: off"
        },
        NATURAL_SCROLL.load(Ordering::Relaxed),
    );
    draw_scrolled_lines(
        fb,
        cx + 24,
        cy + 168,
        cw.saturating_sub(48),
        ch.saturating_sub(190),
        &lines,
        desktop.input_scroll,
    );
}

fn draw_display(
    fb: &mut Framebuffer,
    layout: ShellLayout,
    desktop: &DesktopState,
    kms_probe: &KmsProbe,
) {
    draw_stage(fb, layout);
    let (cx, cy, cw, ch) = layout.content();
    card(fb, cx, cy, cw, ch, "Display diagnostics");
    toolbar_button(fb, cx + 24, cy + 62, 160, "Probe KMS", false);
    fb.text(
        cx + 204,
        cy + 70,
        &clip(&kms_probe.summary, cw / 12),
        WARN,
        2,
    );

    let lines = display_lines(fb.backend_name(), kms_probe);
    draw_scrolled_lines(
        fb,
        cx + 24,
        cy + 116,
        cw.saturating_sub(48),
        ch.saturating_sub(140),
        &lines,
        desktop.display_scroll,
    );
}

fn draw_scrolled_lines(
    fb: &mut Framebuffer,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    lines: &[String],
    scroll: usize,
) {
    let rows = h / 24;
    let mut row_y = y;
    for line in lines.iter().skip(scroll).take(rows) {
        fb.text(x, row_y, &clip(line, w / 8), TEXT, 1);
        row_y += 24;
    }

    if lines.len() > rows {
        let label = format!(
            "scroll {}/{}",
            scroll.saturating_add(1).min(lines.len()),
            lines.len()
        );
        fb.text(
            x + w.saturating_sub(120),
            y + h.saturating_sub(22),
            &label,
            MUTED,
            1,
        );
    }
}

fn draw_browser(fb: &mut Framebuffer, layout: ShellLayout, desktop: &DesktopState) {
    draw_stage(fb, layout);
    let (cx, cy, cw, ch) = layout.content();
    fb.rect(cx, cy, cw, ch, Color(18, 23, 29));
    fb.rect(cx, cy, cw, 48, Color(28, 36, 43));
    fb.text(cx + 24, cy + 14, "Browser", TEXT, 3);
    fb.text(
        cx + 148,
        cy + 22,
        &clip(&desktop.browser_title, cw / 12),
        Color(184, 196, 204),
        2,
    );
    toolbar_button(fb, cx + 24, cy + 66, 88, "Home", false);
    toolbar_button(
        fb,
        cx + 124,
        cy + 66,
        68,
        "Back",
        desktop.browser_history_index > 0,
    );
    toolbar_button(
        fb,
        cx + 204,
        cy + 66,
        88,
        "Forward",
        desktop.browser_history_index + 1 < desktop.browser_history.len(),
    );
    toolbar_button(fb, cx + 304, cy + 66, 104, "Reload", false);
    toolbar_button(fb, cx + 420, cy + 66, 76, "Save", false);
    toolbar_button(fb, cx + 508, cy + 66, 96, "Bookmark", false);
    fb.text(
        cx + 620,
        cy + 74,
        &clip(&desktop.browser_status, cw / 14),
        WARN,
        1,
    );
    let address_fill = if desktop.browser_address_focused {
        Color(242, 248, 246)
    } else {
        Color(228, 235, 238)
    };
    fb.rect(cx + 24, cy + 116, cw.saturating_sub(48), 38, address_fill);
    fb.text(
        cx + 42,
        cy + 130,
        &clip(&desktop.browser_url, cw / 10),
        INK,
        2,
    );
    let mut bx = cx + 24;
    for (label, _) in &desktop.browser_bookmarks {
        toolbar_button(fb, bx, cy + 166, 142, label, false);
        bx += 154;
    }
    fb.rect(
        cx + 24,
        cy + 214,
        cw.saturating_sub(48),
        2,
        Color(70, 84, 94),
    );

    if desktop.browser_body.is_empty() {
        let lines = vec![
            "Ulori Browser is currently a Rust HTTP reader.".to_string(),
            "It resolves DNS, opens TCP/TLS, follows redirects, and renders pages in reader mode."
                .to_string(),
            "Use Save to keep the current page under Documents/Web Clips.".to_string(),
        ];
        draw_scrolled_lines(
            fb,
            cx + 24,
            cy + 236,
            cw.saturating_sub(48),
            ch.saturating_sub(260),
            &lines,
            0,
        );
    } else {
        draw_scrolled_lines(
            fb,
            cx + 24,
            cy + 236,
            cw.saturating_sub(48),
            ch.saturating_sub(260),
            &desktop.browser_body,
            desktop.browser_scroll,
        );
    }
}

fn draw_network(fb: &mut Framebuffer, layout: ShellLayout, desktop: &DesktopState) {
    draw_stage(fb, layout);
    let (cx, cy, cw, ch) = layout.content();
    card(fb, cx, cy, cw, ch, "Network");
    let lines = network_lines();
    draw_scrolled_lines(
        fb,
        cx + 24,
        cy + 52,
        cw.saturating_sub(48),
        ch.saturating_sub(70),
        &lines,
        desktop.network_scroll,
    );
}

fn draw_persistence(fb: &mut Framebuffer, layout: ShellLayout, desktop: &DesktopState) {
    draw_stage(fb, layout);
    let (cx, cy, cw, ch) = layout.content();
    card(fb, cx, cy, cw, ch, "Persistence");
    let lines = persistence_lines();
    draw_scrolled_lines(
        fb,
        cx + 24,
        cy + 52,
        cw.saturating_sub(48),
        ch.saturating_sub(70),
        &lines,
        desktop.persistence_scroll,
    );
}

fn draw_web_engine(fb: &mut Framebuffer, layout: ShellLayout, desktop: &DesktopState) {
    draw_stage(fb, layout);
    let (cx, cy, cw, ch) = layout.content();
    card(fb, cx, cy, cw, ch, "Web Engine");
    let lines = web_engine_lines();
    draw_scrolled_lines(
        fb,
        cx + 24,
        cy + 52,
        cw.saturating_sub(48),
        ch.saturating_sub(70),
        &lines,
        desktop.web_engine_scroll,
    );
}

fn draw_services(fb: &mut Framebuffer, layout: ShellLayout, desktop: &DesktopState) {
    draw_stage(fb, layout);
    let (cx, cy, cw, ch) = layout.content();
    card(fb, cx, cy, cw, ch, "Services");
    let lines = service_lines();
    draw_scrolled_lines(
        fb,
        cx + 24,
        cy + 52,
        cw.saturating_sub(48),
        ch.saturating_sub(70),
        &lines,
        desktop.services_scroll,
    );
}

fn input_lines(input: &InputState, diagnostics: &InputDiagnostics) -> Vec<String> {
    let mut lines = vec![
        "Pointer diagnostics and device state".to_string(),
        format!("Cursor: {}, {}", input.x, input.y),
        format!("Key events: {}", diagnostics.key_events),
        format!("Mouse events: {}", diagnostics.mouse_events),
        format!("Raw input: {}", diagnostics.raw_events),
        format!("Button events: {}", diagnostics.button_events),
        format!("Last: {}", diagnostics.last_sample),
        format!("Last button: {}", diagnostics.last_button),
        format!("Active pointer: {}", diagnostics.active_pointer),
        format!("/dev/input/mice: {}", yes_no(diagnostics.mice_exists)),
        format!("/dev/psaux: {}", yes_no(diagnostics.psaux_exists)),
        "Registered input:".to_string(),
    ];
    lines.extend(
        diagnostics
            .input_devices
            .iter()
            .map(|device| format!("  {device}")),
    );
    lines.push("Event nodes:".to_string());
    lines.extend(
        diagnostics
            .event_devices
            .iter()
            .map(|device| format!("  {device}")),
    );
    lines.push("Loaded modules:".to_string());
    lines.extend(
        diagnostics
            .loaded_modules
            .iter()
            .map(|module| format!("  {module}")),
    );
    lines.push("Boot log:".to_string());
    lines.extend(diagnostics.boot_log.iter().map(|line| format!("  {line}")));
    lines
}

fn display_lines(renderer: &str, kms_probe: &KmsProbe) -> Vec<String> {
    let mut lines = vec![
        format!("Current renderer: {renderer}"),
        "Target renderer: DRM/KMS dumb buffer".to_string(),
        format!("Probe: {}", kms_probe.summary),
        format!(
            "/dev/dri/card0: {}",
            yes_no(Path::new("/dev/dri/card0").exists())
        ),
        format!(
            "/dev/dri/renderD128: {}",
            yes_no(Path::new("/dev/dri/renderD128").exists())
        ),
        format!("PCI display: {}", read_pci_display_summary()),
        format!("DRM sysfs: {}", read_drm_sysfs_summary()),
        "DRM modules:".to_string(),
    ];
    lines.extend(
        read_loaded_display_modules()
            .into_iter()
            .map(|module| format!("  {module}")),
    );
    lines.push("DRM boot log:".to_string());
    lines.extend(
        read_display_runtime_log()
            .into_iter()
            .map(|line| format!("  {line}")),
    );
    lines.extend(
        read_display_boot_log()
            .into_iter()
            .map(|line| format!("  {line}")),
    );
    lines
}

fn network_lines() -> Vec<String> {
    let mut lines = vec!["Interfaces:".to_string()];
    lines.extend(read_net_interfaces());
    lines.push("Routes:".to_string());
    lines.extend(command_lines("/bin/ip", &["route"]));
    lines.push("DNS:".to_string());
    lines.extend(
        fs::read_to_string("/etc/resolv.conf")
            .unwrap_or_else(|_| "no /etc/resolv.conf".to_string())
            .lines()
            .map(ToOwned::to_owned),
    );
    lines.push("Init log:".to_string());
    lines.extend(
        fs::read_to_string("/var/lib/ulori/network-init.log")
            .or_else(|_| fs::read_to_string("/var/lib/ulori/network-init-rust.log"))
            .unwrap_or_else(|_| "no network init log".to_string())
            .lines()
            .map(ToOwned::to_owned),
    );
    lines.push("Hotplug log:".to_string());
    lines.extend(
        fs::read_to_string("/var/lib/ulori/network-hotplug.log")
            .unwrap_or_else(|_| "no network hotplug log".to_string())
            .lines()
            .rev()
            .take(24)
            .map(ToOwned::to_owned),
    );
    lines
}

fn persistence_lines() -> Vec<String> {
    let active = Path::new("/state/.ulori-state-version").exists()
        || is_mountpoint("/state")
        || is_mountpoint("/home")
        || is_mountpoint("/var/lib/ulori");
    let mut lines = vec![
        format!(
            "Persistence: {}",
            if active { "active" } else { "inactive" }
        ),
        "Mode: live ISO plus writable ULORI_STATE partition/image".to_string(),
        format!("/state mounted: {}", yes_no(is_mountpoint("/state"))),
        format!("/home persisted: {}", yes_no(is_mountpoint("/home"))),
        format!(
            "/var/lib/ulori persisted: {}",
            yes_no(is_mountpoint("/var/lib/ulori"))
        ),
        "Space:".to_string(),
    ];
    lines.extend(command_lines(
        "/bin/df",
        &["-h", "/state", "/home", "/var/lib/ulori"],
    ));
    lines.push("Block devices:".to_string());
    lines.extend(command_lines("/bin/blkid", &[]));
    lines.push("Persistence boot log:".to_string());
    lines.extend(
        fs::read_to_string("/var/lib/ulori/persistence-init.log")
            .unwrap_or_else(|_| "no persistence-init.log".to_string())
            .lines()
            .map(ToOwned::to_owned),
    );
    lines
}

fn web_engine_lines() -> Vec<String> {
    let mut lines = vec![
        "Compatibility browser engine track".to_string(),
        "The default Browser remains the Rust Ulori Reader for private docs-first browsing."
            .to_string(),
        "This page probes external engines without coupling them to the desktop shell.".to_string(),
        String::new(),
    ];
    lines.extend(ulori_browser_engine::status_lines());
    lines.push(String::new());
    lines.push("Near-term integration plan:".to_string());
    lines.push(
        "  1. Keep Reader for fast docs, history, bookmarks, saved clips, and agent parsing."
            .to_string(),
    );
    lines.push(
        "  2. Stage one compatibility engine behind /usr/bin/ulori-browser-engine.".to_string(),
    );
    lines.push(
        "  3. Route downloads, files, clipboard, and network through Ulori brokers.".to_string(),
    );
    lines.push("  4. Add Browser controls for Reader vs Compatibility mode per site.".to_string());
    lines
}

fn service_lines() -> Vec<String> {
    let mut lines = vec![
        "Rust supervisor status".to_string(),
        "Model: ulori-init reads /etc/ulori/services/*.service and supervises helpers.".to_string(),
        "Session: ulori-gui is still supervised as the primary foreground session.".to_string(),
        String::new(),
        "Service manifests:".to_string(),
    ];

    let mut manifests = read_service_manifests();
    if manifests.is_empty() {
        lines.push("  no service manifests found".to_string());
    } else {
        lines.append(&mut manifests);
    }

    lines.push(String::new());
    lines.push("Supervisor log:".to_string());
    lines.extend(read_tail_lines("/var/lib/ulori/service-supervisor.log", 18));
    lines.push(String::new());
    lines.push("Service logs:".to_string());
    lines.extend(read_service_logs());
    lines
}

fn read_service_manifests() -> Vec<String> {
    let Ok(entries) = fs::read_dir("/etc/ulori/services") else {
        return Vec::new();
    };
    let mut output = Vec::new();
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();

    for path in paths {
        if !path.is_file() {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("unknown.service");
        output.push(format!("  {name}"));
        let text = fs::read_to_string(&path).unwrap_or_default();
        for line in text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
        {
            output.push(format!("    {line}"));
        }
    }

    output
}

fn read_service_logs() -> Vec<String> {
    let Ok(entries) = fs::read_dir("/var/lib/ulori/services") else {
        return vec!["  no service logs yet".to_string()];
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    let mut output = Vec::new();

    for path in paths.into_iter().take(8) {
        if !path.is_file() {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("service.log");
        output.push(format!("  {name}"));
        output.extend(
            read_tail_lines(&display_path(&path), 8)
                .into_iter()
                .map(|line| format!("    {line}")),
        );
    }

    if output.is_empty() {
        output.push("  no service logs yet".to_string());
    }
    output
}

fn read_tail_lines(path: &str, limit: usize) -> Vec<String> {
    fs::read_to_string(path)
        .unwrap_or_else(|_| format!("no {path}"))
        .lines()
        .rev()
        .take(limit)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(ToOwned::to_owned)
        .collect()
}

fn is_mountpoint(target: &str) -> bool {
    let Ok(mounts) = fs::read_to_string("/proc/mounts") else {
        return false;
    };
    mounts
        .lines()
        .filter_map(|line| line.split_whitespace().nth(1))
        .any(|mount| mount == target)
}

fn fetch_browser(desktop: &mut DesktopState) {
    record_browser_history(desktop);
    desktop.browser_status = format!("Fetching {} ...", desktop.browser_url);
    match fetch_http_url(&desktop.browser_url) {
        Ok(page) => {
            desktop.browser_title = page.title;
            desktop.browser_body = page.lines;
            desktop.browser_source = page.source;
            desktop.browser_scroll = 0;
            desktop.browser_status = format!("Fetched {}", desktop.browser_url);
        }
        Err(error) => {
            desktop.browser_body = Vec::new();
            desktop.browser_source = String::new();
            desktop.browser_status = format!("Fetch failed: {error}");
        }
    }
}

fn record_browser_history(desktop: &mut DesktopState) {
    if desktop.browser_history.is_empty() {
        desktop.browser_history.push(desktop.browser_url.clone());
        desktop.browser_history_index = 0;
        return;
    }

    if desktop
        .browser_history
        .get(desktop.browser_history_index)
        .is_some_and(|url| url == &desktop.browser_url)
    {
        return;
    }

    let keep = desktop.browser_history_index.saturating_add(1);
    desktop.browser_history.truncate(keep);
    desktop.browser_history.push(desktop.browser_url.clone());
    desktop.browser_history_index = desktop.browser_history.len().saturating_sub(1);
    let _ = persist_browser_history(&desktop.browser_history);
}

fn browser_go_history(desktop: &mut DesktopState, direction: i32) {
    if direction < 0 {
        if desktop.browser_history_index == 0 {
            desktop.browser_status = "No back history".to_string();
            return;
        }
        desktop.browser_history_index = desktop.browser_history_index.saturating_sub(1);
    } else if desktop.browser_history_index + 1 < desktop.browser_history.len() {
        desktop.browser_history_index += 1;
    } else {
        desktop.browser_status = "No forward history".to_string();
        return;
    }

    if let Some(url) = desktop
        .browser_history
        .get(desktop.browser_history_index)
        .cloned()
    {
        desktop.browser_url = url;
        desktop.browser_address_focused = false;
        fetch_browser(desktop);
    }
}

fn default_browser_bookmarks() -> Vec<(String, String)> {
    vec![
        ("Example".to_string(), "https://example.com/".to_string()),
        ("Rust".to_string(), "https://www.rust-lang.org/".to_string()),
        ("Docs.rs".to_string(), "https://docs.rs/".to_string()),
        ("CERN".to_string(), "http://info.cern.ch/".to_string()),
    ]
}

fn load_browser_history() -> Vec<String> {
    fs::read_to_string("/var/lib/ulori/browser-history.txt")
        .ok()
        .map(|body| {
            body.lines()
                .map(str::trim)
                .filter(|line| line.starts_with("http://") || line.starts_with("https://"))
                .take(128)
                .map(ToOwned::to_owned)
                .collect::<Vec<_>>()
        })
        .filter(|items| !items.is_empty())
        .unwrap_or_default()
}

fn persist_browser_history(history: &[String]) -> io::Result<()> {
    fs::create_dir_all("/var/lib/ulori")?;
    let start = history.len().saturating_sub(128);
    fs::write(
        "/var/lib/ulori/browser-history.txt",
        history[start..].join("\n") + "\n",
    )
}

fn load_browser_bookmarks() -> Vec<(String, String)> {
    let mut bookmarks = fs::read_to_string("/var/lib/ulori/browser-bookmarks.tsv")
        .ok()
        .map(|body| {
            body.lines()
                .filter_map(|line| {
                    let (label, url) = line.split_once('\t')?;
                    (url.starts_with("http://") || url.starts_with("https://"))
                        .then(|| (label.to_string(), url.to_string()))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    if bookmarks.is_empty() {
        bookmarks = default_browser_bookmarks();
        let _ = persist_browser_bookmarks(&bookmarks);
    }
    bookmarks
}

fn persist_browser_bookmarks(bookmarks: &[(String, String)]) -> io::Result<()> {
    fs::create_dir_all("/var/lib/ulori")?;
    let body = bookmarks
        .iter()
        .map(|(label, url)| format!("{}\t{}", label.replace('\t', " "), url))
        .collect::<Vec<_>>()
        .join("\n");
    fs::write("/var/lib/ulori/browser-bookmarks.tsv", body + "\n")
}

fn add_browser_bookmark(desktop: &mut DesktopState) -> io::Result<()> {
    if desktop
        .browser_bookmarks
        .iter()
        .any(|(_, url)| url == &desktop.browser_url)
    {
        return Ok(());
    }

    let label = clip(&desktop.browser_title, 18);
    desktop
        .browser_bookmarks
        .push((label, desktop.browser_url.clone()));
    persist_browser_bookmarks(&desktop.browser_bookmarks)
}

fn save_browser_clip(desktop: &DesktopState) -> io::Result<PathBuf> {
    let dir = PathBuf::from("/home/ulori/Documents/Web Clips");
    fs::create_dir_all(&dir)?;
    let filename = format!("{}.txt", slugify_filename(&desktop.browser_title));
    let path = unique_path(dir.join(filename));
    let body = format!(
        "{}\n{}\n\n{}\n",
        desktop.browser_title,
        desktop.browser_url,
        desktop.browser_body.join("\n")
    );
    fs::write(&path, body)?;
    Ok(path)
}

fn slugify_filename(value: &str) -> String {
    let mut out = value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() {
                ch.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>();
    while out.contains("--") {
        out = out.replace("--", "-");
    }
    let out = out.trim_matches('-');
    if out.is_empty() {
        "web-clip".to_string()
    } else {
        out.chars().take(48).collect()
    }
}

fn unique_path(path: PathBuf) -> PathBuf {
    if !path.exists() {
        return path;
    }

    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("web-clip")
        .to_string();
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("txt")
        .to_string();
    let parent = path
        .parent()
        .unwrap_or_else(|| Path::new("/"))
        .to_path_buf();
    for index in 2..1000 {
        let candidate = parent.join(format!("{stem}-{index}.{ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    path
}

fn read_net_interfaces() -> Vec<String> {
    let Ok(entries) = fs::read_dir("/sys/class/net") else {
        return vec!["none".to_string()];
    };

    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let carrier = fs::read_to_string(entry.path().join("carrier"))
                .unwrap_or_else(|_| "?".to_string())
                .trim()
                .to_string();
            let operstate = fs::read_to_string(entry.path().join("operstate"))
                .unwrap_or_else(|_| "?".to_string())
                .trim()
                .to_string();
            Some(format!("{name}: state={operstate} carrier={carrier}"))
        })
        .collect()
}

fn command_lines(program: &str, args: &[&str]) -> Vec<String> {
    Command::new(program)
        .args(args)
        .output()
        .ok()
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_else(|| vec![format!("{program} unavailable")])
}

struct BrowserPage {
    title: String,
    lines: Vec<String>,
    source: String,
}

struct BrowserResponse {
    final_url: String,
    body: String,
    location: Option<String>,
}

struct UrlParts {
    scheme: UrlScheme,
    host: String,
    port: u16,
    path: String,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum UrlScheme {
    Http,
    Https,
}

fn fetch_http_url(url: &str) -> io::Result<BrowserPage> {
    let response = fetch_url_following_redirects(url, 0)?;
    let final_url = response.final_url;
    let title = extract_title(&response.body).unwrap_or_else(|| final_url.clone());
    let text = render_reader_text(&response.body, 88);
    let mut lines = text
        .lines()
        .map(str::trim)
        .map(clean_reader_line)
        .filter(|line| !line.is_empty())
        .take(400)
        .collect::<Vec<_>>();
    let media = extract_media_lines(&response.body, &final_url);
    if !media.is_empty() {
        lines.push("".to_string());
        lines.push("Media".to_string());
        lines.extend(media);
    }
    Ok(BrowserPage {
        title,
        lines,
        source: response.body,
    })
}

fn fetch_url_following_redirects(url: &str, redirects: usize) -> io::Result<BrowserResponse> {
    if redirects > 4 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "too many redirects",
        ));
    }

    let response = fetch_url_once(url)?;
    if let Some(location) = response.location.clone() {
        let next = resolve_redirect(url, &location)?;
        fetch_url_following_redirects(&next, redirects + 1)
    } else {
        Ok(response)
    }
}

fn fetch_url_once(url: &str) -> io::Result<BrowserResponse> {
    let parts = parse_browser_url(url)?;
    let response = match parts.scheme {
        UrlScheme::Http => fetch_plain_http(&parts)?,
        UrlScheme::Https => fetch_https(&parts)?,
    };
    let (headers, body) = split_http_response(&response);
    let location = redirect_location(headers);
    let body = if headers
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        decode_chunked_body(body)
    } else {
        body.to_string()
    };

    Ok(BrowserResponse {
        final_url: url.to_string(),
        body,
        location,
    })
}

fn fetch_plain_http(parts: &UrlParts) -> io::Result<String> {
    let mut stream = TcpStream::connect((parts.host.as_str(), parts.port))?;
    stream.set_read_timeout(Some(Duration::from_secs(6)))?;
    stream.set_write_timeout(Some(Duration::from_secs(6)))?;
    let request = http_request(&parts.host, &parts.path);
    stream.write_all(request.as_bytes())?;
    read_http_response(stream, false)
}

fn fetch_https(parts: &UrlParts) -> io::Result<String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut root_store = rustls::RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let config = rustls::ClientConfig::builder()
        .with_root_certificates(root_store)
        .with_no_client_auth();
    let server_name = rustls::pki_types::ServerName::try_from(parts.host.clone())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid tls host"))?;
    let connection = rustls::ClientConnection::new(Arc::new(config), server_name)
        .map_err(|error| io::Error::new(io::ErrorKind::ConnectionAborted, error.to_string()))?;
    let tcp = TcpStream::connect((parts.host.as_str(), parts.port))?;
    tcp.set_read_timeout(Some(Duration::from_secs(8)))?;
    tcp.set_write_timeout(Some(Duration::from_secs(8)))?;
    let mut stream = rustls::StreamOwned::new(connection, tcp);
    let request = http_request(&parts.host, &parts.path);
    stream.write_all(request.as_bytes())?;
    read_http_response(stream, true)
}

fn read_http_response(mut stream: impl Read, tolerate_tls_eof: bool) -> io::Result<String> {
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; 8192];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => bytes.extend_from_slice(&buffer[..read]),
            Err(error)
                if tolerate_tls_eof && is_tls_close_notify_eof(&error) && !bytes.is_empty() =>
            {
                break;
            }
            Err(error) => return Err(error),
        }
    }

    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn is_tls_close_notify_eof(error: &io::Error) -> bool {
    let message = error.to_string();
    matches!(
        error.kind(),
        io::ErrorKind::UnexpectedEof
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::InvalidData
    ) && message.contains("close_notify")
}

fn http_request(host: &str, path: &str) -> String {
    format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: Ulori/0.1\r\nAccept: text/html,text/plain,*/*\r\nConnection: close\r\n\r\n"
    )
}

fn split_http_response(response: &str) -> (&str, &str) {
    response
        .split_once("\r\n\r\n")
        .or_else(|| response.split_once("\n\n"))
        .unwrap_or(("", response))
}

fn redirect_location(headers: &str) -> Option<String> {
    let status = headers.lines().next().unwrap_or_default();
    let is_redirect = status.contains(" 301 ")
        || status.contains(" 302 ")
        || status.contains(" 303 ")
        || status.contains(" 307 ")
        || status.contains(" 308 ");
    if !is_redirect {
        return None;
    }

    headers.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("location")
            .then(|| value.trim().to_string())
    })
}

fn decode_chunked_body(body: &str) -> String {
    let mut rest = body;
    let mut out = String::new();

    loop {
        let Some((size_line, after_size)) = rest.split_once("\r\n") else {
            return body.to_string();
        };
        let size_hex = size_line.split(';').next().unwrap_or("").trim();
        let Ok(size) = usize::from_str_radix(size_hex, 16) else {
            return body.to_string();
        };
        if size == 0 {
            return out;
        }
        if after_size.len() < size {
            return body.to_string();
        }
        out.push_str(&after_size[..size]);
        rest = after_size.get(size + 2..).unwrap_or("");
    }
}

fn parse_browser_url(url: &str) -> io::Result<UrlParts> {
    let (scheme, rest) = if let Some(rest) = url.strip_prefix("http://") {
        (UrlScheme::Http, rest)
    } else if let Some(rest) = url.strip_prefix("https://") {
        (UrlScheme::Https, rest)
    } else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "use http:// or https://",
        ));
    };

    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    if host.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "missing host"));
    }
    let (host, port) = parse_host_port(host, scheme)?;
    Ok(UrlParts {
        scheme,
        host,
        port,
        path: format!("/{}", path),
    })
}

fn parse_host_port(host: &str, scheme: UrlScheme) -> io::Result<(String, u16)> {
    let default_port = if scheme == UrlScheme::Https { 443 } else { 80 };
    if let Some((name, port)) = host.rsplit_once(':') {
        if !name.is_empty() && port.chars().all(|ch| ch.is_ascii_digit()) {
            return Ok((
                name.to_string(),
                port.parse()
                    .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid url port"))?,
            ));
        }
    }
    Ok((host.to_string(), default_port))
}

fn resolve_redirect(base_url: &str, location: &str) -> io::Result<String> {
    if location.starts_with("http://") || location.starts_with("https://") {
        return Ok(location.to_string());
    }

    let base = parse_browser_url(base_url)?;
    if location.starts_with('/') {
        return Ok(format!(
            "{}://{}{}",
            scheme_label(base.scheme),
            base.host,
            location
        ));
    }

    let base_dir = base.path.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("");
    Ok(format!(
        "{}://{}{}/{}",
        scheme_label(base.scheme),
        base.host,
        base_dir,
        location
    ))
}

fn scheme_label(scheme: UrlScheme) -> &'static str {
    match scheme {
        UrlScheme::Http => "http",
        UrlScheme::Https => "https",
    }
}

fn extract_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title>")? + "<title>".len();
    let end = lower[start..].find("</title>")? + start;
    Some(html[start..end].trim().to_string())
}

fn render_reader_text(html: &str, width: usize) -> String {
    let cleaned = strip_non_content_tags(html);
    html2text::from_read(cleaned.as_bytes(), width).unwrap_or_else(|_| html_to_text(&cleaned))
}

fn clean_reader_line(line: &str) -> String {
    let mut out = line
        .replace('\u{fffd}', "")
        .replace("[?]", "")
        .replace("(?)", "")
        .replace(" ? ", " ")
        .replace("  ", " ");
    while out.contains("  ") {
        out = out.replace("  ", " ");
    }
    let out = out.trim();
    if out == "?" || out == "*" || out == "[]" {
        String::new()
    } else {
        out.to_string()
    }
}

fn strip_non_content_tags(html: &str) -> String {
    let mut out = html.to_string();
    for tag in ["script", "style", "noscript", "svg", "canvas"] {
        out = strip_tag_block(&out, tag);
    }
    out
}

fn strip_tag_block(html: &str, tag: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    let open = format!("<{tag}");
    let close = format!("</{tag}>");

    loop {
        let lower = rest.to_ascii_lowercase();
        let Some(start) = lower.find(&open) else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..start]);
        let after_start = &rest[start..];
        let lower_after = after_start.to_ascii_lowercase();
        if let Some(end) = lower_after.find(&close) {
            rest = &after_start[end + close.len()..];
        } else {
            break;
        }
    }

    out
}

fn extract_media_lines(html: &str, base_url: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for tag in find_html_tags(html, "img").into_iter().take(16) {
        if let Some(src) = attr_value(&tag, "src") {
            let label = attr_value(&tag, "alt")
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| "image".to_string());
            lines.push(format!(
                "Image: {} - {}",
                clean_reader_line(&label),
                resolve_media_url(base_url, &src)
            ));
        }
    }

    for tag_name in ["video", "source", "iframe"] {
        for tag in find_html_tags(html, tag_name).into_iter().take(8) {
            if let Some(src) = attr_value(&tag, "src").or_else(|| attr_value(&tag, "poster")) {
                let kind = if tag_name == "iframe" {
                    "Embed"
                } else {
                    "Video"
                };
                lines.push(format!("{kind}: {}", resolve_media_url(base_url, &src)));
            }
        }
    }

    lines.truncate(28);
    lines
}

fn find_html_tags(html: &str, tag: &str) -> Vec<String> {
    let mut tags = Vec::new();
    let mut rest = html;
    let needle = format!("<{tag}");
    loop {
        let lower = rest.to_ascii_lowercase();
        let Some(start) = lower.find(&needle) else {
            break;
        };
        let after = &rest[start..];
        let Some(end) = after.find('>') else {
            break;
        };
        tags.push(after[..=end].to_string());
        rest = &after[end + 1..];
    }
    tags
}

fn attr_value(tag: &str, attr: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle = format!("{attr}=");
    let start = lower.find(&needle)? + needle.len();
    let value = &tag[start..];
    let mut chars = value.chars();
    let quote = chars.next()?;
    if quote == '"' || quote == '\'' {
        let rest = &value[quote.len_utf8()..];
        let end = rest.find(quote)?;
        Some(rest[..end].trim().to_string())
    } else {
        let end = value
            .find(|ch: char| ch.is_whitespace() || ch == '>')
            .unwrap_or(value.len());
        Some(value[..end].trim().trim_matches('/').to_string())
    }
}

fn resolve_media_url(base_url: &str, media_url: &str) -> String {
    if media_url.starts_with("http://")
        || media_url.starts_with("https://")
        || media_url.starts_with("data:")
    {
        return media_url.to_string();
    }

    resolve_redirect(base_url, media_url).unwrap_or_else(|_| media_url.to_string())
}

fn html_to_text(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    let mut entity = String::new();
    let mut in_entity = false;

    for ch in html.chars() {
        match ch {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => in_tag = false,
            '&' if !in_tag => {
                in_entity = true;
                entity.clear();
            }
            ';' if in_entity => {
                in_entity = false;
                out.push_str(match entity.as_str() {
                    "amp" => "&",
                    "lt" => "<",
                    "gt" => ">",
                    "quot" => "\"",
                    "nbsp" => " ",
                    _ => " ",
                });
            }
            _ if in_tag => {}
            _ if in_entity => entity.push(ch),
            _ => out.push(ch),
        }
    }

    out
}

fn card(fb: &mut Framebuffer, x: usize, y: usize, w: usize, h: usize, title: &str) {
    fb.rect(x, y, w, h, PANEL);
    fb.rect(x, y, w, 34, PANEL_2);
    fb.rect(x, y + 34, w, 2, ACCENT);
    fb.text(x + 16, y + 10, title, TEXT, 2);
}

fn toolbar_button(fb: &mut Framebuffer, x: usize, y: usize, w: usize, label: &str, active: bool) {
    let fill = if active { ACCENT } else { PANEL_2 };
    let text = if active { BLACK } else { TEXT };

    fb.rect(x, y, w, 34, fill);
    fb.rect(x, y + 32, w, 2, if active { TEXT } else { ACCENT });
    fb.text(x + 10, y + 10, label, text, 2);
}

fn draw_cursor(fb: &mut Framebuffer, input: &InputState) {
    let color = if input.left_down { WARN } else { CURSOR };
    let x = input.x;
    let y = input.y;
    let outer = if input.left_down { ACCENT } else { PANEL_2 };

    fb.rect(x.saturating_sub(4), y.saturating_sub(1), 9, 3, outer);
    fb.rect(x.saturating_sub(1), y.saturating_sub(4), 3, 9, outer);
    fb.rect(x.saturating_sub(2), y.saturating_sub(2), 5, 5, color);
}

fn clip(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        value.to_string()
    } else {
        let mut out = value
            .chars()
            .take(max.saturating_sub(3))
            .collect::<String>();
        out.push_str("...");
        out
    }
}

fn read_virtual_size() -> Option<(usize, usize)> {
    let value = fs::read_to_string("/sys/class/graphics/fb0/virtual_size").ok()?;
    let mut parts = value.trim().split(',');
    let width = parts.next()?.parse().ok()?;
    let height = parts.next()?.parse().ok()?;
    Some((width, height))
}

fn kms_enabled() -> bool {
    fs::read_to_string("/proc/cmdline")
        .map(|cmdline| !cmdline.split_whitespace().any(|arg| arg == "ulori.fbdev=1"))
        .unwrap_or(true)
}

#[derive(Clone, Copy, Debug)]
enum UiEvent {
    Key(u8),
    MouseMove {
        dx: i32,
        dy: i32,
    },
    MouseAbs {
        x: i32,
        y: i32,
        min_x: i32,
        max_x: i32,
        min_y: i32,
        max_y: i32,
    },
    MouseButton {
        pressed: bool,
        code: u16,
    },
    Tap,
    Scroll {
        delta: i32,
    },
    InputSample {
        source: &'static str,
        event_type: u16,
        code: u16,
        value: i32,
    },
}

#[derive(Clone, Copy, Debug)]
struct InputState {
    x: usize,
    y: usize,
    max_x: usize,
    max_y: usize,
    left_down: bool,
}

#[derive(Clone, Debug)]
struct InputDiagnostics {
    event_devices: Vec<String>,
    input_devices: Vec<String>,
    active_pointer: String,
    loaded_modules: Vec<String>,
    boot_log: Vec<String>,
    mice_exists: bool,
    psaux_exists: bool,
    key_events: usize,
    mouse_events: usize,
    raw_events: usize,
    button_events: usize,
    last_sample: String,
    last_button: String,
}

#[derive(Clone, Debug)]
struct KmsProbe {
    summary: String,
}

impl Default for KmsProbe {
    fn default() -> Self {
        Self {
            summary: "KMS not tested yet".to_string(),
        }
    }
}

impl KmsProbe {
    fn run() -> Self {
        let _ = fs::write(
            "/var/lib/ulori/display-init.log",
            "Ulori display init\nkms: runtime button probe\n",
        );

        let summary = if !Path::new("/dev/dri/card0").exists() {
            "/dev/dri/card0 missing".to_string()
        } else {
            match KmsDisplay::probe("/dev/dri/card0") {
                Ok(()) => "KMS probe passed; display server can scan out".to_string(),
                Err(error) => format!("KMS probe failed: {error}"),
            }
        };

        append_display_log(&format!("kms: probe summary: {summary}"));
        Self { summary }
    }
}

fn read_file_entries(broker: &FileBroker, path: &Path) -> Vec<FileEntry> {
    broker.list(path).unwrap_or_else(|_| {
        vec![
            FileEntry {
                name: "Ulori Whitepaper Notes".to_string(),
                is_dir: true,
                size: 0,
            },
            FileEntry {
                name: "capability-audit.txt".to_string(),
                is_dir: false,
                size: 1430,
            },
            FileEntry {
                name: "agent-workspace".to_string(),
                is_dir: true,
                size: 0,
            },
        ]
    })
}

fn display_path(path: &Path) -> String {
    path.to_string_lossy()
        .strip_prefix("/home/ulori")
        .map(|path| {
            if path.is_empty() {
                "~".to_string()
            } else {
                format!("~{path}")
            }
        })
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn selected_file_preview(desktop: &DesktopState) -> Option<String> {
    let name = desktop.selected_file.as_ref()?;
    let path = desktop.current_path.join(name);
    desktop
        .file_broker
        .read_text_preview(&path, 16 * 1024)
        .ok()?
}

fn selected_path(desktop: &DesktopState) -> Option<PathBuf> {
    desktop
        .selected_file
        .as_ref()
        .map(|name| desktop.current_path.join(name))
}

fn unique_child_name(parent: &Path, base: &str, ext: &str) -> String {
    let first = if ext.is_empty() {
        base.to_string()
    } else {
        format!("{base}.{ext}")
    };
    if !parent.join(&first).exists() {
        return first;
    }

    for index in 2..1000 {
        let candidate = if ext.is_empty() {
            format!("{base} {index}")
        } else {
            format!("{base} {index}.{ext}")
        };
        if !parent.join(&candidate).exists() {
            return candidate;
        }
    }

    first
}

impl InputDiagnostics {
    fn scan() -> Self {
        let event_devices = fs::read_dir("/dev/input")
            .map(|entries| {
                entries
                    .flatten()
                    .filter_map(|entry| entry.file_name().into_string().ok())
                    .filter(|name| name.starts_with("event"))
                    .collect()
            })
            .unwrap_or_default();
        let input_devices = read_proc_input_devices();
        let active_pointer = discover_pointer_devices()
            .into_iter()
            .next()
            .map(|device| format!("{} ({})", device.name, device.event))
            .unwrap_or_else(|| "none".to_string());

        Self {
            event_devices,
            input_devices,
            active_pointer,
            loaded_modules: read_loaded_input_modules(),
            boot_log: read_boot_log(),
            mice_exists: Path::new("/dev/input/mice").exists(),
            psaux_exists: Path::new("/dev/psaux").exists(),
            key_events: 0,
            mouse_events: 0,
            raw_events: 0,
            button_events: 0,
            last_sample: "none".to_string(),
            last_button: "none".to_string(),
        }
    }
}

fn read_loaded_input_modules() -> Vec<String> {
    let Ok(body) = fs::read_to_string("/proc/modules") else {
        return Vec::new();
    };

    body.lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| {
            matches!(
                *name,
                "evdev"
                    | "psmouse"
                    | "serio_raw"
                    | "usbhid"
                    | "hid"
                    | "hid_generic"
                    | "vboxguest"
                    | "virtio_input"
                    | "xhci_hcd"
                    | "xhci_pci"
                    | "drm"
                    | "drm_kms_helper"
                    | "vboxvideo"
                    | "vmwgfx"
                    | "virtio_gpu"
            )
        })
        .map(ToOwned::to_owned)
        .collect()
}

fn read_loaded_display_modules() -> Vec<String> {
    let Ok(body) = fs::read_to_string("/proc/modules") else {
        return Vec::new();
    };

    body.lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| {
            matches!(
                *name,
                "drm"
                    | "drm_kms_helper"
                    | "ttm"
                    | "drm_ttm_helper"
                    | "drm_vram_helper"
                    | "vboxvideo"
                    | "vmwgfx"
                    | "drm_shmem_helper"
                    | "virtio_gpu"
            )
        })
        .map(ToOwned::to_owned)
        .collect()
}

fn read_drm_sysfs_summary() -> String {
    let Ok(entries) = fs::read_dir("/sys/class/drm") else {
        return "none".to_string();
    };

    let names = entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect::<Vec<_>>();

    if names.is_empty() {
        "none".to_string()
    } else {
        names.join(",")
    }
}

fn read_pci_display_summary() -> String {
    let Ok(entries) = fs::read_dir("/sys/bus/pci/devices") else {
        return "none".to_string();
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let class = fs::read_to_string(path.join("class")).unwrap_or_default();
        if !class.trim_start_matches("0x").starts_with("03") {
            continue;
        }

        let vendor = fs::read_to_string(path.join("vendor")).unwrap_or_default();
        let device = fs::read_to_string(path.join("device")).unwrap_or_default();
        return format!(
            "{} vendor={} device={}",
            entry.file_name().to_string_lossy(),
            vendor.trim(),
            device.trim()
        );
    }

    "none".to_string()
}

fn is_primary_button(code: u16) -> bool {
    code == 0 || code == 0x110
}

fn read_display_boot_log() -> Vec<String> {
    fs::read_to_string("/var/lib/ulori/input-init.log")
        .unwrap_or_else(|_| "no input-init.log".to_string())
        .lines()
        .filter(|line| {
            line.contains("drm")
                || line.contains("ttm")
                || line.contains("vbox")
                || line.contains("virtio")
                || line.contains("video")
                || line.contains("status")
        })
        .take(14)
        .map(ToOwned::to_owned)
        .collect()
}

fn read_display_runtime_log() -> Vec<String> {
    fs::read_to_string("/var/lib/ulori/display-init.log")
        .unwrap_or_else(|_| "no display-init.log".to_string())
        .lines()
        .take(12)
        .map(ToOwned::to_owned)
        .collect()
}

fn read_boot_log() -> Vec<String> {
    fs::read_to_string("/var/lib/ulori/input-init.log")
        .unwrap_or_else(|_| "no input-init.log".to_string())
        .lines()
        .take(10)
        .map(ToOwned::to_owned)
        .collect()
}

fn read_proc_input_devices() -> Vec<String> {
    let Ok(body) = fs::read_to_string("/proc/bus/input/devices") else {
        return Vec::new();
    };

    body.lines()
        .filter_map(|line| {
            let line = line.trim();
            line.strip_prefix("N: Name=")
                .map(|name| name.trim_matches('"').to_string())
        })
        .collect()
}

impl InputState {
    fn new(width: usize, height: usize) -> Self {
        Self {
            x: width / 2,
            y: height / 2,
            max_x: width.saturating_sub(1),
            max_y: height.saturating_sub(1),
            left_down: false,
        }
    }

    fn move_by(&mut self, dx: i32, dy: i32) {
        self.x = clamp_delta(self.x, dx, self.max_x);
        self.y = clamp_delta(self.y, dy, self.max_y);
    }

    fn move_abs_x(&mut self, value: i32, min: i32, max: i32) {
        self.x = scale_absolute(value, min, max, self.max_x);
    }

    fn move_abs_y(&mut self, value: i32, min: i32, max: i32) {
        self.y = scale_absolute(value, min, max, self.max_y);
    }
}

fn clamp_delta(current: usize, delta: i32, max: usize) -> usize {
    if delta.is_negative() {
        current.saturating_sub(delta.unsigned_abs() as usize)
    } else {
        current.saturating_add(delta as usize).min(max)
    }
}

fn yes_no(value: bool) -> &'static str {
    if value {
        "yes"
    } else {
        "no"
    }
}

fn spawn_input_threads() -> Receiver<UiEvent> {
    let (tx, rx) = mpsc::channel();
    let mut pointer_devices = discover_pointer_devices();
    let keyboard_devices = discover_keyboard_devices();
    let has_event_pointer = !pointer_devices.is_empty();
    for (index, device) in pointer_devices.iter_mut().enumerate() {
        device.use_motion = index == 0;
    }

    if keyboard_devices.is_empty() {
        let key_tx = tx.clone();
        thread::spawn(move || {
            let mut stdin = io::stdin();
            loop {
                let mut byte = [0_u8; 1];
                if stdin.read_exact(&mut byte).is_err() {
                    break;
                }
                if key_tx.send(UiEvent::Key(byte[0])).is_err() {
                    break;
                }
            }
        });
    } else {
        for device in keyboard_devices {
            let key_tx = tx.clone();
            thread::spawn(move || read_evdev_keyboard(device, key_tx));
        }
    }

    for device in pointer_devices {
        let mouse_tx = tx.clone();
        thread::spawn(move || read_evdev(device, mouse_tx));
    }

    if !has_event_pointer {
        for path in ["/dev/input/mice", "/dev/psaux"] {
            if Path::new(path).exists() {
                let mouse_tx = tx.clone();
                let path = path.to_string();
                thread::spawn(move || read_ps2_mouse(path, mouse_tx));
            }
        }
    }

    rx
}

#[derive(Clone, Debug)]
struct PointerDevice {
    event: String,
    name: String,
    path: PathBuf,
    use_motion: bool,
    mode: PointerMode,
}

#[derive(Clone, Debug)]
struct KeyboardDevice {
    event: String,
    name: String,
    path: PathBuf,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PointerMode {
    Relative,
    Touchpad,
    Absolute,
}

fn discover_pointer_devices() -> Vec<PointerDevice> {
    let mut devices = parse_proc_input_blocks()
        .into_iter()
        .filter(|device| {
            let name = device.name.to_ascii_lowercase();
            let handlers = device.handlers.to_ascii_lowercase();
            handlers
                .split_whitespace()
                .any(|handler| handler.starts_with("mouse"))
                || name.contains("mouse")
                || name.contains("touchpad")
                || name.contains("trackpad")
                || name.contains("tablet")
                || name.contains("pointer")
        })
        .filter_map(|device| {
            let event = device
                .handlers
                .split_whitespace()
                .find(|handler| handler.starts_with("event"))?
                .to_string();
            Some(PointerDevice {
                path: PathBuf::from(format!("/dev/input/{event}")),
                event,
                mode: pointer_mode(&device.name),
                name: device.name,
                use_motion: false,
            })
        })
        .collect::<Vec<_>>();

    devices.sort_by_key(|device| {
        let name = device.name.to_ascii_lowercase();
        if name.contains("virtualbox") {
            0
        } else if device.mode == PointerMode::Relative && name.contains("mouse") {
            1
        } else if device.mode == PointerMode::Touchpad {
            2
        } else if device.mode == PointerMode::Absolute {
            3
        } else {
            4
        }
    });

    devices
}

fn discover_keyboard_devices() -> Vec<KeyboardDevice> {
    let mut devices = parse_proc_input_blocks()
        .into_iter()
        .filter(|device| {
            let handlers = device.handlers.to_ascii_lowercase();
            let name = device.name.to_ascii_lowercase();
            handlers.split_whitespace().any(|handler| handler == "kbd") || name.contains("keyboard")
        })
        .filter_map(|device| {
            let event = device
                .handlers
                .split_whitespace()
                .find(|handler| handler.starts_with("event"))?
                .to_string();
            Some(KeyboardDevice {
                path: PathBuf::from(format!("/dev/input/{event}")),
                event,
                name: device.name,
            })
        })
        .collect::<Vec<_>>();

    devices.sort_by(|a, b| a.event.cmp(&b.event));
    devices
}

fn pointer_mode(name: &str) -> PointerMode {
    let name = name.to_ascii_lowercase();
    if name.contains("touchpad")
        || name.contains("trackpad")
        || name.contains("synaptics")
        || name.contains("elan")
    {
        PointerMode::Touchpad
    } else if name.contains("touchscreen")
        || name.contains("tablet")
        || name.contains("digitizer")
        || name.contains("virtualbox")
    {
        PointerMode::Absolute
    } else {
        PointerMode::Relative
    }
}

#[derive(Default)]
struct ProcInputDevice {
    name: String,
    handlers: String,
}

fn parse_proc_input_blocks() -> Vec<ProcInputDevice> {
    let Ok(body) = fs::read_to_string("/proc/bus/input/devices") else {
        return Vec::new();
    };

    body.split("\n\n")
        .map(|block| {
            let mut device = ProcInputDevice::default();
            for line in block.lines().map(str::trim) {
                if let Some(name) = line.strip_prefix("N: Name=") {
                    device.name = name.trim_matches('"').to_string();
                } else if let Some(handlers) = line.strip_prefix("H: Handlers=") {
                    device.handlers = handlers.to_string();
                }
            }
            device
        })
        .filter(|device| !device.name.is_empty())
        .collect()
}

fn read_evdev(device: PointerDevice, tx: mpsc::Sender<UiEvent>) {
    let Ok(mut file) = File::open(&device.path) else {
        return;
    };
    let mut buffer = [0_u8; 24];
    let abs_x = read_abs_axis(&file, 0x00).or_else(|| read_abs_axis(&file, 0x35));
    let abs_y = read_abs_axis(&file, 0x01).or_else(|| read_abs_axis(&file, 0x36));
    let mut pending_x = None;
    let mut pending_y = None;
    let mut last_x = None;
    let mut last_y = None;
    let mut touch_active = device.mode != PointerMode::Touchpad;
    let mut touch_samples = 0_u16;
    let mut touch_motion = 0_i32;
    let mut touch_started = Instant::now();
    let mut two_finger_active = false;
    let mut raw_sample_counter = 0_u8;

    loop {
        if file.read_exact(&mut buffer).is_err() {
            break;
        }

        let event_type = u16::from_ne_bytes([buffer[16], buffer[17]]);
        let code = u16::from_ne_bytes([buffer[18], buffer[19]]);
        let value = i32::from_ne_bytes([buffer[20], buffer[21], buffer[22], buffer[23]]);

        raw_sample_counter = raw_sample_counter.wrapping_add(1);
        if raw_sample_counter == 0 {
            let sample = UiEvent::InputSample {
                source: "evdev",
                event_type,
                code,
                value,
            };
            if tx.send(sample).is_err() {
                break;
            }
        }

        let event = match (event_type, code) {
            (0x02, 0x00) if device.use_motion => Some(UiEvent::MouseMove { dx: value, dy: 0 }),
            (0x02, 0x01) if device.use_motion => Some(UiEvent::MouseMove { dx: 0, dy: value }),
            (0x02, 0x08) => Some(UiEvent::Scroll { delta: value }),
            (0x01, 0x14d) if device.mode == PointerMode::Touchpad => {
                two_finger_active = value != 0;
                None
            }
            (0x01, 0x145) if device.mode == PointerMode::Touchpad => {
                if value != 0 {
                    touch_active = true;
                    touch_samples = 0;
                    touch_motion = 0;
                    touch_started = Instant::now();
                    last_x = None;
                    last_y = None;
                    pending_x = None;
                    pending_y = None;
                    None
                } else {
                    end_touchpad_touch(
                        &mut touch_active,
                        &mut touch_samples,
                        &mut touch_motion,
                        &mut last_x,
                        &mut last_y,
                        &mut pending_x,
                        &mut pending_y,
                        touch_started,
                    )
                }
            }
            (0x03, 0x00 | 0x35) => {
                pending_x = Some(value);
                None
            }
            (0x03, 0x01 | 0x36) => {
                pending_y = Some(value);
                None
            }
            (0x01, 0x14a) if device.mode == PointerMode::Touchpad => {
                if value != 0 {
                    touch_active = true;
                    touch_samples = 0;
                    touch_motion = 0;
                    touch_started = Instant::now();
                    last_x = None;
                    last_y = None;
                    pending_x = None;
                    pending_y = None;
                    None
                } else {
                    end_touchpad_touch(
                        &mut touch_active,
                        &mut touch_samples,
                        &mut touch_motion,
                        &mut last_x,
                        &mut last_y,
                        &mut pending_x,
                        &mut pending_y,
                        touch_started,
                    )
                }
            }
            (0x00, 0x00) if device.use_motion => match (pending_x, pending_y) {
                (Some(x), Some(y)) if device.mode == PointerMode::Absolute => {
                    pending_x = None;
                    pending_y = None;
                    match (abs_x, abs_y) {
                        (Some(x_axis), Some(y_axis)) => Some(UiEvent::MouseAbs {
                            x,
                            y,
                            min_x: x_axis.minimum,
                            max_x: x_axis.maximum,
                            min_y: y_axis.minimum,
                            max_y: y_axis.maximum,
                        }),
                        _ => None,
                    }
                }
                (Some(x), Some(y)) if device.mode == PointerMode::Touchpad => {
                    pending_x = None;
                    pending_y = None;
                    if !touch_active {
                        last_x = Some(x);
                        last_y = Some(y);
                        None
                    } else {
                        let event = match (last_x, last_y) {
                            (Some(prev_x), Some(prev_y)) => {
                                let dx = touchpad_delta(x, prev_x);
                                let dy = touchpad_delta(y, prev_y);
                                touch_samples = touch_samples.saturating_add(1);
                                touch_motion = touch_motion.saturating_add(
                                    dx.unsigned_abs() as i32 + dy.unsigned_abs() as i32,
                                );
                                if two_finger_active && dy != 0 {
                                    let delta = if NATURAL_SCROLL.load(Ordering::Relaxed) {
                                        -dy
                                    } else {
                                        dy
                                    };
                                    Some(UiEvent::Scroll { delta })
                                } else if dx == 0 && dy == 0 {
                                    None
                                } else {
                                    Some(UiEvent::MouseMove { dx, dy })
                                }
                            }
                            _ => None,
                        };
                        last_x = Some(x);
                        last_y = Some(y);
                        event
                    }
                }
                _ => None,
            },
            (0x01, 0x100..=0x15f) => Some(UiEvent::MouseButton {
                pressed: value != 0,
                code,
            }),
            _ => None,
        };

        if let Some(event) = event {
            if tx.send(event).is_err() {
                break;
            }
        }
    }
}

fn read_evdev_keyboard(device: KeyboardDevice, tx: mpsc::Sender<UiEvent>) {
    let Ok(mut file) = File::open(&device.path) else {
        return;
    };
    let _ = grab_evdev(&file, true);
    let _ = append_input_log(&format!(
        "keyboard: grabbed {} ({})",
        device.name, device.event
    ));

    let mut buffer = [0_u8; 24];
    let mut shift = false;

    loop {
        if file.read_exact(&mut buffer).is_err() {
            break;
        }

        let event_type = u16::from_ne_bytes([buffer[16], buffer[17]]);
        let code = u16::from_ne_bytes([buffer[18], buffer[19]]);
        let value = i32::from_ne_bytes([buffer[20], buffer[21], buffer[22], buffer[23]]);

        if tx
            .send(UiEvent::InputSample {
                source: "kbd",
                event_type,
                code,
                value,
            })
            .is_err()
        {
            break;
        }

        if event_type != 0x01 {
            continue;
        }

        if matches!(code, 42 | 54) {
            shift = value != 0;
            continue;
        }

        if value == 0 {
            continue;
        }

        if let Some(key) = evdev_key_to_ascii(code, shift) {
            if tx.send(UiEvent::Key(key)).is_err() {
                break;
            }
        }
    }

    let _ = grab_evdev(&file, false);
}

fn grab_evdev(file: &File, enabled: bool) -> io::Result<()> {
    let value: i32 = if enabled { 1 } else { 0 };
    let result = unsafe { ioctl(file.as_raw_fd(), EVIOCGRAB, &value) };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn append_input_log(line: &str) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open("/var/lib/ulori/input-init.log")?;
    writeln!(file, "{line}")
}

fn evdev_key_to_ascii(code: u16, shift: bool) -> Option<u8> {
    let ch = match code {
        2 => {
            if shift {
                b'!'
            } else {
                b'1'
            }
        }
        3 => {
            if shift {
                b'@'
            } else {
                b'2'
            }
        }
        4 => {
            if shift {
                b'#'
            } else {
                b'3'
            }
        }
        5 => {
            if shift {
                b'$'
            } else {
                b'4'
            }
        }
        6 => {
            if shift {
                b'%'
            } else {
                b'5'
            }
        }
        7 => {
            if shift {
                b'^'
            } else {
                b'6'
            }
        }
        8 => {
            if shift {
                b'&'
            } else {
                b'7'
            }
        }
        9 => {
            if shift {
                b'*'
            } else {
                b'8'
            }
        }
        10 => {
            if shift {
                b'('
            } else {
                b'9'
            }
        }
        11 => {
            if shift {
                b')'
            } else {
                b'0'
            }
        }
        12 => {
            if shift {
                b'_'
            } else {
                b'-'
            }
        }
        13 => {
            if shift {
                b'+'
            } else {
                b'='
            }
        }
        14 => 8,
        16 => letter(b'q', shift),
        17 => letter(b'w', shift),
        18 => letter(b'e', shift),
        19 => letter(b'r', shift),
        20 => letter(b't', shift),
        21 => letter(b'y', shift),
        22 => letter(b'u', shift),
        23 => letter(b'i', shift),
        24 => letter(b'o', shift),
        25 => letter(b'p', shift),
        26 => {
            if shift {
                b'{'
            } else {
                b'['
            }
        }
        27 => {
            if shift {
                b'}'
            } else {
                b']'
            }
        }
        28 => b'\n',
        30 => letter(b'a', shift),
        31 => letter(b's', shift),
        32 => letter(b'd', shift),
        33 => letter(b'f', shift),
        34 => letter(b'g', shift),
        35 => letter(b'h', shift),
        36 => letter(b'j', shift),
        37 => letter(b'k', shift),
        38 => letter(b'l', shift),
        39 => {
            if shift {
                b':'
            } else {
                b';'
            }
        }
        40 => {
            if shift {
                b'"'
            } else {
                b'\''
            }
        }
        41 => {
            if shift {
                b'~'
            } else {
                b'`'
            }
        }
        43 => {
            if shift {
                b'|'
            } else {
                b'\\'
            }
        }
        44 => letter(b'z', shift),
        45 => letter(b'x', shift),
        46 => letter(b'c', shift),
        47 => letter(b'v', shift),
        48 => letter(b'b', shift),
        49 => letter(b'n', shift),
        50 => letter(b'm', shift),
        51 => {
            if shift {
                b'<'
            } else {
                b','
            }
        }
        52 => {
            if shift {
                b'>'
            } else {
                b'.'
            }
        }
        53 => {
            if shift {
                b'?'
            } else {
                b'/'
            }
        }
        57 => b' ',
        _ => return None,
    };
    Some(ch)
}

fn letter(lower: u8, shift: bool) -> u8 {
    if shift {
        lower.to_ascii_uppercase()
    } else {
        lower
    }
}

fn read_abs_axis(file: &File, axis: u16) -> Option<InputAbsInfo> {
    let mut info = InputAbsInfo::default();
    let request = eviocgabs(axis);
    let result = unsafe { ioctl(file.as_raw_fd(), request, &mut info) };

    if result == 0 && info.maximum > info.minimum {
        Some(info)
    } else {
        None
    }
}

fn eviocgabs(axis: u16) -> usize {
    const IOC_READ: usize = 2;
    const IOC_NRBITS: usize = 8;
    const IOC_TYPEBITS: usize = 8;
    const IOC_SIZEBITS: usize = 14;
    const IOC_NRSHIFT: usize = 0;
    const IOC_TYPESHIFT: usize = IOC_NRSHIFT + IOC_NRBITS;
    const IOC_SIZESHIFT: usize = IOC_TYPESHIFT + IOC_TYPEBITS;
    const IOC_DIRSHIFT: usize = IOC_SIZESHIFT + IOC_SIZEBITS;

    (IOC_READ << IOC_DIRSHIFT)
        | ((std::mem::size_of::<InputAbsInfo>()) << IOC_SIZESHIFT)
        | ((b'E' as usize) << IOC_TYPESHIFT)
        | (((0x40 + axis) as usize) << IOC_NRSHIFT)
}

fn read_ps2_mouse(path: impl AsRef<Path>, tx: mpsc::Sender<UiEvent>) {
    let Ok(mut file) = File::open(path) else {
        return;
    };
    let mut packet = [0_u8; 3];

    loop {
        if file.read_exact(&mut packet).is_err() {
            break;
        }

        let left = packet[0] & 0x01 != 0;
        let dx = packet[1] as i8 as i32;
        let dy = -(packet[2] as i8 as i32);

        if tx
            .send(UiEvent::InputSample {
                source: "mice",
                event_type: 0,
                code: packet[0] as u16,
                value: ((dx & 0xff) << 8) | (dy & 0xff),
            })
            .is_err()
        {
            break;
        }

        if dx != 0 || dy != 0 {
            if tx.send(UiEvent::MouseMove { dx, dy }).is_err() {
                break;
            }
        }

        if tx
            .send(UiEvent::MouseButton {
                pressed: left,
                code: 0,
            })
            .is_err()
        {
            break;
        }
    }
}

fn scale_absolute(value: i32, min: i32, max_value: i32, screen_max: usize) -> usize {
    let range = max_value.saturating_sub(min).max(1) as usize;
    let normalized = value
        .saturating_sub(min)
        .clamp(0, max_value.saturating_sub(min)) as usize;
    normalized.saturating_mul(screen_max) / range
}

fn touchpad_delta(current: i32, previous: i32) -> i32 {
    let delta = current.saturating_sub(previous);
    if delta.unsigned_abs() > 900 {
        0
    } else if delta.unsigned_abs() < 2 {
        0
    } else {
        (delta / 3).clamp(-72, 72)
    }
}

fn end_touchpad_touch(
    touch_active: &mut bool,
    touch_samples: &mut u16,
    touch_motion: &mut i32,
    last_x: &mut Option<i32>,
    last_y: &mut Option<i32>,
    pending_x: &mut Option<i32>,
    pending_y: &mut Option<i32>,
    touch_started: Instant,
) -> Option<UiEvent> {
    *touch_active = false;
    let was_tap = touch_started.elapsed() <= Duration::from_millis(380)
        && *touch_samples <= 36
        && *touch_motion < 240;
    *touch_samples = 0;
    *touch_motion = 0;
    *last_x = None;
    *last_y = None;
    *pending_x = None;
    *pending_y = None;
    was_tap.then_some(UiEvent::Tap)
}

fn read_usize(path: &str) -> Option<usize> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

struct RawMode;

impl RawMode {
    fn enter() -> Self {
        let _ = Command::new("/bin/sh")
            .arg("-c")
            .arg("stty raw -echo < /dev/tty")
            .status();
        Self
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        let _ = Command::new("/bin/sh")
            .arg("-c")
            .arg("stty sane < /dev/tty")
            .status();
    }
}

fn glyph(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0x0e, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        'B' => [0x1e, 0x11, 0x11, 0x1e, 0x11, 0x11, 0x1e],
        'C' => [0x0f, 0x10, 0x10, 0x10, 0x10, 0x10, 0x0f],
        'D' => [0x1e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1e],
        'E' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x1f],
        'F' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x10],
        'G' => [0x0f, 0x10, 0x10, 0x13, 0x11, 0x11, 0x0f],
        'H' => [0x11, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        'I' => [0x1f, 0x04, 0x04, 0x04, 0x04, 0x04, 0x1f],
        'J' => [0x01, 0x01, 0x01, 0x01, 0x11, 0x11, 0x0e],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1f],
        'M' => [0x11, 0x1b, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
        'P' => [0x1e, 0x11, 0x11, 0x1e, 0x10, 0x10, 0x10],
        'Q' => [0x0e, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0d],
        'R' => [0x1e, 0x11, 0x11, 0x1e, 0x14, 0x12, 0x11],
        'S' => [0x0f, 0x10, 0x10, 0x0e, 0x01, 0x01, 0x1e],
        'T' => [0x1f, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x0a, 0x0a, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0a],
        'X' => [0x11, 0x11, 0x0a, 0x04, 0x0a, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0a, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1f, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1f],
        '0' => [0x0e, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0e],
        '1' => [0x04, 0x0c, 0x04, 0x04, 0x04, 0x04, 0x0e],
        '2' => [0x0e, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1f],
        '3' => [0x1e, 0x01, 0x01, 0x0e, 0x01, 0x01, 0x1e],
        '4' => [0x02, 0x06, 0x0a, 0x12, 0x1f, 0x02, 0x02],
        '5' => [0x1f, 0x10, 0x10, 0x1e, 0x01, 0x01, 0x1e],
        '6' => [0x0e, 0x10, 0x10, 0x1e, 0x11, 0x11, 0x0e],
        '7' => [0x1f, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0e, 0x11, 0x11, 0x0e, 0x11, 0x11, 0x0e],
        '9' => [0x0e, 0x11, 0x11, 0x0f, 0x01, 0x01, 0x0e],
        ':' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x00],
        '/' => [0x01, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10],
        '-' => [0x00, 0x00, 0x00, 0x1f, 0x00, 0x00, 0x00],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1f],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0c, 0x0c],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x0c, 0x04, 0x08],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '"' => [0x0a, 0x0a, 0x0a, 0x00, 0x00, 0x00, 0x00],
        ' ' => [0x00; 7],
        _ => [0x00, 0x00, 0x0e, 0x02, 0x04, 0x00, 0x04],
    }
}
