//! `Platform` on Win32

use super::window::*;
use super::*;
use crate::args::{EventType, VolumeAction};
use crate::config::Mode;
use crate::platform::*;
use crate::tree::App;
use crate::util::*;
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::process::{ChildStdin, Command, Stdio};
use windows::core::{w, PCWSTR};
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

struct Tracked {
    app: App,
    kind: WindowKind,
    hidden: Option<Hidden>,
    /// The last requested position, and where the window was when it was requested again
    applied: Option<(RECT, Option<RECT>)>,
}

#[derive(Clone, Copy)]
enum Hidden {
    Cloaked,
    /// Fallback. The window was at this position
    OffScreen(RECT),
}

pub type Subscriber = (Vec<EventType>, mpsc::Sender<String>);

#[derive(Default)]
pub struct Shared {
    tracked: RefCell<HashMap<WindowId, Tracked>>,
    out_of_reach: RefCell<HashMap<u32, bool>>,
    watchdog: RefCell<Option<ChildStdin>>,
    pub subscribers: RefCell<Vec<Subscriber>>,
    /// --read-only: look, but don't touch
    pub read_only: Cell<bool>,
    /// For development: manage only windows of this app
    pub only_app: RefCell<Option<String>>,
}

pub struct Native(pub std::rc::Rc<Shared>);

const OFF_SCREEN: i32 = 32000;
const ASYNC_MOVE: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(
    SWP_NOACTIVATE.0 | SWP_NOZORDER.0 | SWP_NOOWNERZORDER.0 | SWP_ASYNCWINDOWPOS.0 | SWP_NOSENDCHANGING.0,
);

impl Shared {
    /// Uncloaks the windows if nospace crashes. See `watchdog`
    pub fn start_watchdog(&self) {
        let Ok(path) = std::env::current_exe() else { return };
        const DETACHED: u32 = 0x0000_0008 | 0x0000_0200; // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
        let mut command = Command::new(path);
        command.arg("--watchdog").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
        if let Ok(mut child) = command.creation_flags(DETACHED).spawn() {
            *self.watchdog.borrow_mut() = child.stdin.take();
        }
    }

    fn tell_watchdog(&self, sign: char, id: WindowId) {
        if let Some(stdin) = self.watchdog.borrow_mut().as_mut() {
            let _ = writeln!(stdin, "{sign}{id}");
        }
    }

    fn set_hidden(&self, id: WindowId, hide: bool) {
        if self.read_only.get() {
            return;
        }
        let mut tracked = self.tracked.borrow_mut();
        let Some(it) = tracked.get_mut(&id) else { return };
        let hwnd = to_hwnd(id);
        match (it.hidden, hide) {
            (None, true) => {
                // First, so that there is no moment when a crash loses the window
                self.tell_watchdog('+', id);
                it.hidden = Some(if cloak::set_cloak(hwnd, true) {
                    Hidden::Cloaked
                } else {
                    let rect = outer_rect(hwnd).unwrap_or_default();
                    let flags = ASYNC_MOVE | SWP_NOSIZE;
                    let _ = unsafe { SetWindowPos(hwnd, None, OFF_SCREEN, rect.top, 0, 0, flags) };
                    Hidden::OffScreen(rect)
                });
            }
            (Some(hidden), false) => {
                match hidden {
                    Hidden::Cloaked => {
                        if !cloak::set_cloak(hwnd, false) && is_cloaked(hwnd) {
                            app::log(&format!("Can't uncloak {id}"));
                            return;
                        }
                    }
                    Hidden::OffScreen(rect) => {
                        // Tiling windows are at their positions already
                        if outer_rect(hwnd).is_some_and(|x| x.left >= OFF_SCREEN) {
                            let flags = ASYNC_MOVE | SWP_NOSIZE;
                            let _ = unsafe { SetWindowPos(hwnd, None, rect.left, rect.top, 0, 0, flags) };
                        }
                    }
                }
                it.hidden = None;
                self.tell_watchdog('-', id);
            }
            _ => {}
        }
    }

    pub fn show_all(&self) {
        let ids: Vec<_> = self.tracked.borrow().keys().copied().collect();
        for id in ids {
            self.set_hidden(id, false);
        }
    }

    pub fn is_tracked(&self, id: WindowId) -> bool {
        self.tracked.borrow().contains_key(&id)
    }

    fn is_app_out_of_reach(&self, pid: u32) -> bool {
        *self.out_of_reach.borrow_mut().entry(pid).or_insert_with(|| is_out_of_reach(pid))
    }

    fn inspect(&self, hwnd: HWND) -> Option<(App, WindowKind)> {
        let kind = kind(hwnd)?;
        // Most of the invisible helper windows have no title. The real ones get it in a moment
        if title(hwnd).is_empty() {
            return None;
        }
        let pid = pid(hwnd);
        if pid == unsafe { GetCurrentProcessId() } || self.is_app_out_of_reach(pid) {
            return None;
        }
        let rect = outer_rect(hwnd)?;
        if rect.right - rect.left <= 1 || rect.bottom - rect.top <= 1 {
            return None;
        }
        let app = window::app(hwnd)?;
        if self.only_app.borrow().as_ref().is_some_and(|x| *x != app.id) {
            return None;
        }
        Some((app, kind))
    }
}

impl Platform for Native {
    fn monitors(&self) -> Vec<Monitor> {
        monitors::monitors()
    }

    fn windows(&self) -> Vec<Candidate> {
        let mut result = vec![];
        let mut alive = std::collections::HashSet::new();
        for hwnd in all_windows() {
            let id = to_id(hwnd);
            if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
                continue;
            }
            let hidden_by_us = self.0.tracked.borrow().get(&id).map(|x| matches!(x.hidden, Some(Hidden::Cloaked)));
            // Cloaked by the app, or on another virtual desktop
            if hidden_by_us != Some(true) && is_cloaked(hwnd) {
                continue;
            }
            if hidden_by_us.is_none() {
                let Some((app, kind)) = self.0.inspect(hwnd) else { continue };
                self.0.tracked.borrow_mut().insert(id, Tracked { app, kind, hidden: None, applied: None });
            } else if let Some(it) = self.0.tracked.borrow_mut().get_mut(&id) {
                // E.g. a browser that was detected while it was playing a fullscreen video, without the title bar
                if it.kind == WindowKind::Dialog && kind(hwnd) == Some(WindowKind::Normal) {
                    it.kind = WindowKind::Normal;
                }
            }
            alive.insert(id);
            let tracked = self.0.tracked.borrow();
            let it = &tracked[&id];
            let rect = visible_rect(hwnd).map(from_rect).unwrap_or_default();
            result.push(Candidate { id, app: it.app.clone(), kind: it.kind, rect });
        }
        let gone: Vec<_> = self.0.tracked.borrow().keys().copied().filter(|x| !alive.contains(x)).collect();
        for id in gone {
            // The app may have only hidden the window
            self.0.set_hidden(id, false);
            self.0.tracked.borrow_mut().remove(&id);
        }
        // Process ids get reused
        self.0.out_of_reach.borrow_mut().clear();
        result.sort_by_key(|x| x.id);
        result
    }

    fn is_alive(&self, id: WindowId) -> bool {
        unsafe { IsWindow(Some(to_hwnd(id))) }.as_bool()
    }

    fn foreground(&self) -> Option<WindowId> {
        Some(unsafe { GetForegroundWindow() }).filter(|x| !x.is_invalid()).map(to_id)
    }

    fn title(&self, id: WindowId) -> String {
        title(to_hwnd(id))
    }

    fn rect(&self, id: WindowId) -> Option<Rect> {
        visible_rect(to_hwnd(id)).map(from_rect)
    }

    fn state(&self, id: WindowId) -> NativeState {
        state(to_hwnd(id))
    }

    fn debug_info(&self, id: WindowId) -> BTreeMap<String, Value> {
        let hwnd = to_hwnd(id);
        let (style, ex) = style(hwnd);
        let owner = unsafe { GetWindow(hwnd, GW_OWNER) }.ok().map(to_id);
        let rect = |x: Option<RECT>| Value::from(x.map(|x| format!("{:?}", from_rect(x))));
        [
            ("Win32.class", class_name(hwnd).into()),
            ("Win32.style", format!("{:#010x}", style.0).into()),
            ("Win32.exStyle", format!("{:#010x}", ex.0).into()),
            ("Win32.owner", owner.into()),
            ("Win32.isCloaked", is_cloaked(hwnd).into()),
            ("Win32.dpi", unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd) }.into()),
            ("Win32.windowRect", rect(outer_rect(hwnd))),
            ("Win32.visibleRect", rect(visible_rect(hwnd))),
            ("Win32.detectedKind", format!("{:?}", kind(hwnd)).into()),
        ]
        .into_iter()
        .map(|x| (x.0.to_string(), x.1))
        .collect()
    }

    fn set_rect(&self, id: WindowId, rect: Rect) {
        let hwnd = to_hwnd(id);
        if self.0.read_only.get() || unsafe { IsIconic(hwnd) }.as_bool() {
            return;
        }
        // Round the edges rather than the size, otherwise gaps between windows differ by a pixel
        let wanted = RECT {
            left: rect.x.round() as i32,
            top: rect.y.round() as i32,
            right: rect.max_x().round() as i32,
            bottom: rect.max_y().round() as i32,
        };
        let is_maximized = unsafe { IsZoomed(hwnd) }.as_bool();
        let (Some(outer), Some(visible)) = (outer_rect(hwnd), visible_rect(hwnd)) else { return };
        let mut tracked = self.0.tracked.borrow_mut();
        let Some(it) = tracked.get_mut(&id) else { return };
        if !is_maximized && visible == wanted {
            it.applied = Some((wanted, None));
            return;
        }
        // Some windows have a minimum size or snap to a grid. Try twice, then leave them alone until something changes
        let seen = match it.applied {
            Some((last, Some(seen))) if last == wanted && seen == visible && !is_maximized => return,
            Some((last, _)) if last == wanted => Some(visible),
            _ => None,
        };
        it.applied = Some((wanted, seen));
        if is_maximized {
            // Restore without the activation, directly to the right place
            let mut placement = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            unsafe {
                if GetWindowPlacement(hwnd, &mut placement).is_ok() {
                    placement.showCmd = SW_SHOWNOACTIVATE.0 as u32;
                    placement.flags = WPF_ASYNCWINDOWPLACEMENT;
                    let _ = SetWindowPlacement(hwnd, &placement);
                }
            }
        }
        // The borders of a maximized window are different. The position is corrected on the next refresh
        let border = |x: i32| if is_maximized { 0 } else { x };
        let (x, y) = (wanted.left - border(visible.left - outer.left), wanted.top - border(visible.top - outer.top));
        let right = wanted.right + border(outer.right - visible.right);
        let bottom = wanted.bottom + border(outer.bottom - visible.bottom);
        let _ = unsafe { SetWindowPos(hwnd, None, x, y, right - x, bottom - y, ASYNC_MOVE) };
        if is_maximized {
            push(Event::Location(id));
        }
    }

    fn show(&self, id: WindowId) {
        self.0.set_hidden(id, false);
    }

    fn hide(&self, id: WindowId) {
        self.0.set_hidden(id, true);
    }

    fn focus(&self, id: WindowId) {
        let hwnd = to_hwnd(id);
        if !self.0.read_only.get() && unsafe { GetForegroundWindow() } != hwnd {
            set_foreground(hwnd);
        }
    }

    fn focus_desktop(&self) {
        if !self.0.read_only.get() {
            set_foreground(unsafe { GetShellWindow() });
        }
    }

    fn set_maximized(&self, id: WindowId, maximized: bool) {
        if !self.0.read_only.get() {
            let _ = unsafe { ShowWindowAsync(to_hwnd(id), if maximized { SW_MAXIMIZE } else { SW_RESTORE }) };
        }
    }

    fn minimize(&self, id: WindowId) {
        if !self.0.read_only.get() {
            let _ = unsafe { ShowWindowAsync(to_hwnd(id), SW_MINIMIZE) };
        }
    }

    fn unminimize(&self, id: WindowId) {
        if !self.0.read_only.get() {
            let _ = unsafe { ShowWindowAsync(to_hwnd(id), SW_RESTORE) };
        }
    }

    fn close(&self, id: WindowId) {
        let _ = unsafe { PostMessageW(Some(to_hwnd(id)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }

    fn quit_app(&self, pid: u32) {
        // There is no message for that. Apps quit after their last window is closed
        let ids: Vec<_> = self.0.tracked.borrow().iter().filter(|x| x.1.app.pid == pid).map(|x| *x.0).collect();
        for id in ids {
            self.close(id);
        }
    }

    fn cursor(&self) -> Point {
        hooks::cursor()
    }

    fn set_cursor(&self, p: Point) {
        let _ = unsafe { SetCursorPos(p.x as i32, p.y as i32) };
    }

    fn is_left_button_down(&self) -> bool {
        unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 }
    }

    fn is_screen_locked(&self) -> bool {
        // The input desktop is accessible only while it's the desktop of the user
        match unsafe { OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) } {
            Ok(desktop) => {
                let _ = unsafe { CloseDesktop(desktop) };
                false
            }
            Err(_) => true,
        }
    }

    fn set_volume(&self, action: VolumeAction, _gui: bool) -> Res<()> {
        audio::set_volume(action)
    }

    fn exec(&self, script: &str, env: &BTreeMap<String, String>) {
        exec::shell(script, env);
    }

    fn exec_program(&self, args: &[String], env: &BTreeMap<String, String>) {
        exec::program(args, env);
    }

    fn show_message(&self, title: &str, body: &str) {
        let (title, body) = (wide(title), wide(body));
        std::thread::spawn(move || unsafe {
            let title = PCWSTR(title.as_ptr());
            // Replace the previous message
            if let Ok(prev) = FindWindowW(w!("#32770"), title) {
                if pid(prev) == GetCurrentProcessId() {
                    let _ = PostMessageW(Some(prev), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
            MessageBoxW(None, PCWSTR(body.as_ptr()), title, MB_OK | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND);
        });
    }

    fn set_bindings(&self, mode: Option<&Mode>) {
        hooks::set_bindings(mode);
    }

    fn set_start_at_login(&self, enabled: bool) {
        // Development runs must not touch the installed version
        if !self.0.read_only.get() && self.0.only_app.borrow().is_none() {
            exec::set_start_at_login(enabled);
        }
    }

    fn set_focus_follows_mouse(&self, enabled: bool) {
        hooks::set_focus_follows_mouse(enabled);
    }

    fn watch_config(&self, path: Option<&std::path::Path>) {
        watch::watch(path);
    }

    fn broadcast(&self, event: EventType, mut json: Value) {
        json["_event"] = event.name().into();
        let text = json.to_string();
        self.0.subscribers.borrow_mut().retain(|x| !x.0.contains(&event) || x.1.send(text.clone()).is_ok());
    }
}

/// Windows lets only the process that has received the last input change the foreground window
fn set_foreground(hwnd: HWND) {
    unsafe {
        let input = [INPUT { r#type: INPUT_MOUSE, ..Default::default() }];
        SendInput(&input, std::mem::size_of::<INPUT>() as i32);
        if SetForegroundWindow(hwnd).as_bool() && GetForegroundWindow() == hwnd {
            return;
        }
        // Borrow the right from the foreground app. A hung app would hang us too
        let foreground = GetForegroundWindow();
        if foreground.is_invalid() || IsHungAppWindow(foreground).as_bool() {
            return;
        }
        let (current, other) = (GetCurrentThreadId(), GetWindowThreadProcessId(foreground, None));
        if AttachThreadInput(current, other, true).as_bool() {
            let _ = SetForegroundWindow(hwnd);
            let _ = AttachThreadInput(current, other, false);
        }
    }
}

/// `nospace-app --watchdog`: a separate process that knows which windows are hidden. Its stdin is closed when nospace
/// exits, even if it crashes or gets killed
pub fn watchdog() {
    let mut hidden = std::collections::BTreeSet::new();
    for line in std::io::stdin().lines().map_while(Result::ok) {
        let Some((sign, id)) = line.split_at_checked(1) else { continue };
        let Ok(id) = id.parse::<WindowId>() else { continue };
        if sign == "+" { hidden.insert(id) } else { hidden.remove(&id) };
    }
    if !hidden.is_empty() {
        app::init_com();
        for id in hidden {
            let hwnd = to_hwnd(id);
            if is_cloaked(hwnd) {
                cloak::set_cloak(hwnd, false);
            } else if outer_rect(hwnd).is_some_and(|x| x.left >= OFF_SCREEN) {
                let _ = unsafe { SetWindowPos(hwnd, None, 100, 100, 0, 0, ASYNC_MOVE | SWP_NOSIZE) };
            }
        }
    }
}

/// Windows that the previous run has left hidden
pub fn uncloak_leftovers(ids: impl Iterator<Item = WindowId>) {
    for id in ids {
        let hwnd = to_hwnd(id);
        if unsafe { IsWindowVisible(hwnd) }.as_bool() && is_cloaked(hwnd) {
            cloak::set_cloak(hwnd, false);
        }
    }
}

/// Changes with every logon. Window handles are valid only within it
pub fn logon_session() -> String {
    use windows::Win32::Security::*;
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return String::new();
        }
        let mut statistics = TOKEN_STATISTICS::default();
        let size = std::mem::size_of::<TOKEN_STATISTICS>() as u32;
        let mut length = 0;
        let _ = GetTokenInformation(token, TokenStatistics, Some(&mut statistics as *mut _ as _), size, &mut length);
        let _ = CloseHandle(token);
        let id = statistics.AuthenticationId;
        format!("{:x}-{:x}", id.HighPart, id.LowPart)
    }
}
