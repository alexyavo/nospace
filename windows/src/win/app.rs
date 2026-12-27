//! The main loop

use super::native::{Native, Shared};
use super::tray::Tray;
use super::*;
use crate::args::{parse_args, Cmd, EventType, Script};
use crate::commands::Env;
use crate::config::{Config, DEFAULT_CONFIG, MAIN_MODE};
use crate::frozen::PersistentState;
use crate::shell::Shell;
use crate::wm::Wm;
use serde_json::json;
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Several events usually come together
const REFRESH_DELAY: Duration = Duration::from_millis(10);
/// When a window closes, Windows may activate a hidden window before we know that the window is closed
const SETTLE_DELAY: Duration = Duration::from_millis(60);
const LOCATION_DELAY: Duration = Duration::from_millis(50);
const SAVE_PERIOD: Duration = Duration::from_secs(2);

const MAIN_CLASS: windows::core::PCWSTR = w!("nospace-main");

#[derive(Default)]
pub struct Options {
    pub config_path: Option<PathBuf>,
    pub read_only: bool,
}

struct App {
    wm: Wm,
    shared: Rc<Shared>,
    tray: Tray,
    session: String,
    refresh_at: Option<Instant>,
    save_at: Option<Instant>,
    saved: String,
    last_error: Option<String>,
}

fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    // Development runs must not touch the state of the installed version
    let name = if std::env::var_os("NOSPACE_ONLY_APP").is_some() { "nospace-dev" } else { "nospace" };
    base.join(name)
}

pub fn log(message: &str) {
    const MAX_SIZE: u64 = 1024 * 1024;
    let path = data_dir().join("nospace.log");
    let _ = std::fs::create_dir_all(data_dir());
    if std::fs::metadata(&path).is_ok_and(|x| x.len() > MAX_SIZE) {
        let _ = std::fs::rename(&path, path.with_extension("old.log"));
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |x| x.as_secs());
        let _ = writeln!(file, "{time} {message}");
    }
}

pub fn init_com() {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
}

unsafe extern "system" fn main_window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    static TASKBAR_CREATED: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    let taskbar_created = *TASKBAR_CREATED.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
    match message {
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED | WM_POWERBROADCAST => push(Event::Changed),
        WM_TRAY if matches!(lparam.0 as u32, WM_LBUTTONUP | WM_RBUTTONUP) => push(Event::ShowMenu),
        // 'taskkill' without '/f', and the uninstaller
        WM_CLOSE => {
            push(Event::Quit);
            return LRESULT(0);
        }
        // The session is ending. The process gets killed right after the return
        WM_ENDSESSION if wparam.0 != 0 => push(Event::Quit),
        _ if message == taskbar_created => push(Event::TaskbarCreated),
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

fn create_main_window() -> windows::core::Result<HWND> {
    unsafe {
        let module = GetModuleHandleW(None)?.into();
        let definition =
            WNDCLASSW { lpfnWndProc: Some(main_window_proc), hInstance: module, lpszClassName: MAIN_CLASS, ..Default::default() };
        RegisterClassW(&definition);
        // Not a message-only window, because those get no broadcasts
        CreateWindowExW(WS_EX_TOOLWINDOW, MAIN_CLASS, w!("nospace"), WS_POPUP, 0, 0, 0, 0, None, None, Some(module), None)
    }
}

/// Returns false if nospace doesn't stop. It's fine if it isn't running
pub fn quit_running() -> bool {
    use windows::Win32::System::Threading::*;
    const TIMEOUT: u32 = 5000;
    unsafe {
        let Ok(hwnd) = FindWindowW(MAIN_CLASS, None) else { return true };
        let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, window::pid(hwnd)) else { return false };
        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        let result = WaitForSingleObject(process, TIMEOUT) == WAIT_OBJECT_0;
        let _ = CloseHandle(process);
        result
    }
}

/// Returns the exit code
pub fn run(options: Options) -> i32 {
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    init_com();
    std::panic::set_hook(Box::new(|info| log(&format!("PANIC {info}\n{}", std::backtrace::Backtrace::force_capture()))));
    if let Err(e) = server::start() {
        log(&format!("Can't start. Is another nospace running? {e}"));
        return 1;
    }
    match create_main_window() {
        Ok(hwnd) => set_main_window(hwnd),
        Err(e) => {
            log(&format!("Can't create the window: {e}"));
            return 1;
        }
    }
    log(&format!("nospace {} started", crate::protocol::version()));
    let shared = Rc::new(Shared::default());
    shared.read_only.set(options.read_only);
    *shared.only_app.borrow_mut() = std::env::var("NOSPACE_ONLY_APP").ok();
    if !options.read_only {
        shared.start_watchdog();
    }
    let mut app = App::new(options, shared.clone());
    hooks::listen_to_windows();
    hooks::start_input_thread();
    app.after_event();
    // Windows must be shown even if there is a bug
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.run()));
    shared.show_all();
    app.tray.remove();
    log("nospace stopped");
    result.map_or(1, |_| 0)
}

impl App {
    fn new(options: Options, shared: Rc<Shared>) -> App {
        let session = native::logon_session();
        let state: Option<PersistentState> = std::fs::read_to_string(data_dir().join("state.json"))
            .ok()
            .and_then(|x| serde_json::from_str(&x).map_err(|e| log(&format!("Can't read the state: {e}"))).ok());
        if let Some(state) = state.as_ref().filter(|x| x.session == session && !options.read_only) {
            native::uncloak_leftovers(state.world.window_ids.iter().copied());
        }
        let mut wm = Wm::new(Box::new(Native(shared.clone())), Config::built_in());
        wm.forced_config_path = options.config_path;
        wm.is_startup = true;
        wm.reload_config(false, false, false);
        if let Some(state) = &state {
            wm.load_display_setups(state);
        }
        wm.init_workspaces();
        wm.startup(state, &session);
        App {
            wm,
            shared,
            tray: Tray::default(),
            session,
            // The windows have been positioned only once
            refresh_at: Some(Instant::now() + SETTLE_DELAY),
            save_at: None,
            saved: String::new(),
            last_error: None,
        }
    }

    fn run(&mut self) {
        loop {
            let deadline = [self.refresh_at, self.save_at].into_iter().flatten().min();
            let timeout = deadline.map_or(u32::MAX, |x| x.saturating_duration_since(Instant::now()).as_millis() as u32 + 1);
            unsafe {
                MsgWaitForMultipleObjectsEx(None, timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                let mut message = MSG::default();
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    if message.message == WM_QUIT {
                        return;
                    }
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            while let Some(event) = pop() {
                if matches!(event, Event::Quit) {
                    self.save();
                    return;
                }
                if self.handle(event) {
                    self.after_event();
                }
            }
            if self.refresh_at.is_some_and(|x| x <= Instant::now()) {
                self.refresh_at = None;
                self.wm.refresh();
                self.after_event();
            }
            if self.save_at.is_some_and(|x| x <= Instant::now()) {
                self.save_at = None;
                self.save();
            }
        }
    }

    fn refresh_in(&mut self, delay: Duration) {
        let at = Instant::now() + delay;
        self.refresh_at = Some(self.refresh_at.map_or(at, |x| x.min(at)));
    }

    /// Returns true if the state might have changed
    fn handle(&mut self, event: Event) -> bool {
        match event {
            Event::Binding(id) => {
                self.wm.trigger_binding(&id);
                self.refresh_in(REFRESH_DELAY);
            }
            Event::Request(request, sender) => {
                let _ = sender.send(self.request(request));
                self.refresh_in(REFRESH_DELAY);
            }
            Event::Subscribe { events, send_initial, sender } => {
                if send_initial {
                    for event in &events {
                        if let Some(text) = self.initial_event(*event) {
                            let _ = sender.send(text);
                        }
                    }
                }
                self.shared.subscribers.borrow_mut().push((events, sender));
                return false;
            }
            Event::Changed => {
                self.refresh_in(REFRESH_DELAY);
                return false;
            }
            Event::Foreground(id) => {
                let workspace = self.wm.window_node(id).and_then(|x| self.wm.workspace_of(x));
                if workspace.is_some_and(|x| !self.wm.is_visible(&x)) {
                    // Overrides an earlier refresh on purpose
                    self.refresh_at = Some(Instant::now() + SETTLE_DELAY);
                } else {
                    self.refresh_in(REFRESH_DELAY);
                }
                return false;
            }
            Event::Location(id) => {
                if hooks::is_dragged(id) {
                    if self.wm.continue_drag() {
                        self.wm.refresh_model();
                        self.wm.layout_workspaces();
                        return true;
                    }
                } else if self.shared.is_tracked(id) {
                    self.refresh_in(LOCATION_DELAY);
                }
                return false;
            }
            Event::DragStart(id) => {
                self.wm.begin_drag(id);
                return false;
            }
            Event::DragEnd => self.wm.end_drag(),
            Event::Click(point) => {
                if self.wm.drag.is_some() || !self.wm.click(point) {
                    return false;
                }
                self.wm.session(|_| {});
                self.wm.native_focus();
            }
            Event::MouseMoved => {
                let window = window::root_at(self.wm.platform.cursor()).map(to_id);
                if self.wm.platform.is_left_button_down() || !self.wm.hover(window) {
                    return false;
                }
                self.wm.refresh_model();
                self.wm.native_focus();
            }
            Event::ConfigChanged | Event::ReloadConfig => {
                let warnings_as_errors = matches!(event, Event::ReloadConfig);
                self.wm.session(|wm| wm.reload_config(false, false, warnings_as_errors));
            }
            Event::ShowMenu => {
                let foreground = unsafe { GetForegroundWindow() };
                tray::show_menu(self.wm.tray_menu(), self.wm.enabled, self.wm.config_warnings);
                let _ = unsafe { SetForegroundWindow(foreground) };
                return false;
            }
            Event::TaskbarCreated => self.tray.forget(),
            Event::FocusWorkspace(name) => {
                self.wm.session(|wm| wm.focus_workspace(&name));
                self.wm.native_focus();
            }
            Event::FocusWindow(id) => {
                self.wm.session(|wm| wm.window_node(id).map(|x| wm.focus_window(x)));
                self.wm.native_focus();
            }
            Event::ToggleEnabled => {
                let args = ["enable".to_string(), "toggle".to_string()];
                if let Ok(command) = parse_args(&args) {
                    self.wm.session(|wm| wm.run_script(&Script::Cmd(command), &Env::default(), ""));
                    self.refresh_in(REFRESH_DELAY);
                }
            }
            Event::OpenConfig => {
                self.open_config();
                return false;
            }
            Event::Quit => unreachable!(),
        }
        true
    }

    fn open_config(&mut self) {
        let path = self.wm.config_path.clone().or_else(|| {
            let path = PathBuf::from(std::env::var_os("USERPROFILE")?).join(".nospace.toml");
            if !path.exists() {
                std::fs::write(&path, DEFAULT_CONFIG).ok()?;
                push(Event::ReloadConfig);
            }
            Some(path)
        });
        if let Some(path) = path {
            exec::program(&["notepad.exe".into(), path.display().to_string()], &self.wm.config.exec_env);
        }
    }

    fn request(&mut self, request: Request) -> Output {
        let fail = |message: &str| Output { exit_code: 2, stderr: vec![message.into()], ..Default::default() };
        // Parsed on the server thread already
        let Ok(command) = parse_args(&request.args) else { return fail("Can't parse the command") };
        if !self.wm.enabled && !matches!(command.cmd, Cmd::Enable { .. }) {
            return fail(
                "nospace server is disabled and doesn't accept commands. \
                You can use 'nospace enable on' to enable the server",
            );
        }
        let env = Env { window_id: request.window_id, workspace: request.workspace };
        let script = Shell::Cmd(command);
        self.wm.session(|wm| wm.run_script(&script, &env, &request.stdin))
    }

    fn initial_event(&self, event: EventType) -> Option<String> {
        let focus = self.wm.focus();
        let window = focus.window.map(|x| self.wm.tree.win(x).id);
        let mut json = match event {
            EventType::FocusChanged => json!({ "windowId": window, "workspace": focus.workspace }),
            EventType::WorkspaceChanged => json!({ "workspace": focus.workspace, "prevWorkspace": focus.workspace }),
            EventType::ModeChanged => json!({ "mode": self.wm.mode }),
            EventType::FocusedMonitorChanged => {
                let monitor = self.wm.monitor_number(&self.wm.workspace_monitor(&focus.workspace).uuid);
                json!({ "workspace": focus.workspace, "monitorId": monitor })
            }
            EventType::WindowDetected | EventType::BindingTriggered => return None,
        };
        json["_event"] = event.name().into();
        Some(json.to_string())
    }

    fn after_event(&mut self) {
        let icon = match &self.wm.mode {
            None => "–".into(),
            Some(mode) if mode != MAIN_MODE => mode.chars().next().unwrap_or(' ').to_uppercase().to_string(),
            Some(_) => self.wm.focused.workspace.clone(),
        };
        self.tray.update(&icon, &self.wm.tray_text());
        if self.save_at.is_none() {
            self.save_at = Some(Instant::now() + SAVE_PERIOD);
        }
    }

    fn save(&mut self) {
        if !self.wm.enabled || self.shared.read_only.get() || self.wm.platform.is_screen_locked() {
            return;
        }
        let Ok(text) = serde_json::to_string(&self.wm.persistent_state(&self.session)) else { return };
        if text == self.saved {
            return;
        }
        // Replace the file atomically
        let path = data_dir().join("state.json");
        let temporary = path.with_extension("tmp");
        let result = std::fs::create_dir_all(data_dir())
            .and_then(|_| std::fs::write(&temporary, &text))
            .and_then(|_| std::fs::rename(&temporary, &path));
        match result {
            Ok(()) => self.saved = text,
            Err(e) if self.last_error.as_ref() != Some(&e.to_string()) => {
                log(&format!("Can't save the state: {e}"));
                self.last_error = Some(e.to_string());
            }
            Err(_) => {}
        }
    }
}
