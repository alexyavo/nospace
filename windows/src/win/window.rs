//! Queries about windows

use super::*;
use crate::platform::{NativeState, WindowKind};
use crate::tree::App;
use crate::util::Rect;
use std::ffi::c_void;
use windows::core::{w, BOOL, PCWSTR, PWSTR};
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Security::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::*;

/// Parts of the shell, which look like regular windows
const IGNORED_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "NotifyIconOverflowWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
    "ForegroundStaging",
    "ApplicationManager_DesktopShellWindow",
    "Windows.UI.Core.CoreWindow",
    "TaskListThumbnailWnd",
    "EdgeUiInputTopWndClass",
    "tooltips_class32",
];

pub fn all_windows() -> Vec<HWND> {
    unsafe extern "system" fn callback(hwnd: HWND, list: LPARAM) -> BOOL {
        unsafe { (*(list.0 as *mut Vec<HWND>)).push(hwnd) };
        true.into()
    }
    let mut list: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumWindows(Some(callback), LPARAM(&mut list as *mut _ as isize));
    }
    list
}

pub fn class_name(hwnd: HWND) -> String {
    let mut buffer = [0; 256];
    let length = unsafe { GetClassNameW(hwnd, &mut buffer) };
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}

pub fn title(hwnd: HWND) -> String {
    // Unlike WM_GETTEXT, never waits for the other process
    let mut buffer = [0; 1024];
    let length = unsafe { GetWindowTextW(hwnd, &mut buffer) };
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}

pub fn style(hwnd: HWND) -> (WINDOW_STYLE, WINDOW_EX_STYLE) {
    unsafe {
        (
            WINDOW_STYLE(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32),
            WINDOW_EX_STYLE(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32),
        )
    }
}

fn dwm_attribute<T: Default>(hwnd: HWND, attribute: DWMWINDOWATTRIBUTE) -> Option<T> {
    let mut value = T::default();
    let size = std::mem::size_of::<T>() as u32;
    unsafe { DwmGetWindowAttribute(hwnd, attribute, &mut value as *mut _ as *mut c_void, size) }.ok()?;
    Some(value)
}

/// By anybody: by us, by virtual desktops, or by the app itself
pub fn is_cloaked(hwnd: HWND) -> bool {
    dwm_attribute::<u32>(hwnd, DWMWA_CLOAKED).unwrap_or(0) != 0
}

pub fn from_rect(r: RECT) -> Rect {
    Rect::new(r.left as f64, r.top as f64, (r.right - r.left) as f64, (r.bottom - r.top) as f64)
}

pub fn outer_rect(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }.ok()?;
    Some(rect)
}

/// Without the invisible borders that Windows 10+ has for resizing
pub fn visible_rect(hwnd: HWND) -> Option<RECT> {
    dwm_attribute::<RECT>(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS).filter(|x| x.right > x.left).or_else(|| outer_rect(hwnd))
}

fn monitor_rect(hwnd: HWND) -> Option<RECT> {
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let found = unsafe { GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) };
    found.as_bool().then_some(info.rcMonitor)
}

fn covers_monitor(hwnd: HWND) -> bool {
    let (Some(r), Some(m)) = (visible_rect(hwnd), monitor_rect(hwnd)) else { return false };
    r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
}

pub fn state(hwnd: HWND) -> NativeState {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            NativeState::Minimized
        } else if IsZoomed(hwnd).as_bool() {
            NativeState::Maximized
        } else if covers_monitor(hwnd) {
            NativeState::Fullscreen
        } else {
            NativeState::Normal
        }
    }
}

/// None: not a window that can be managed. The visibility isn't checked here
pub fn kind(hwnd: HWND) -> Option<WindowKind> {
    let (style, ex) = style(hwnd);
    let class = class_name(hwnd);
    let is_app = ex.contains(WS_EX_APPWINDOW);
    if style.contains(WS_CHILD)
        || ex.contains(WS_EX_TOOLWINDOW) && !is_app
        || ex.contains(WS_EX_NOACTIVATE) && !is_app
        // Click-through overlays
        || ex.contains(WS_EX_TRANSPARENT)
        || IGNORED_CLASSES.contains(&class.as_str())
    {
        return None;
    }
    let owner = unsafe { GetWindow(hwnd, GW_OWNER) }.ok().filter(|x| !x.is_invalid());
    let has_caption = style.contains(WS_CAPTION);
    let is_resizable = style.contains(WS_THICKFRAME);
    if !has_caption && !is_resizable && !style.contains(WS_SYSMENU) {
        // Splash screens, menus, notifications. And borderless fullscreen games
        return covers_monitor(hwnd).then_some(WindowKind::Dialog);
    }
    let is_dialog = owner.is_some_and(|x| unsafe { IsWindowVisible(x) }.as_bool())
        || !is_resizable
        || !style.contains(WS_MAXIMIZEBOX)
        || ex.contains(WS_EX_TOPMOST)
        || ex.contains(WS_EX_DLGMODALFRAME)
        || class == "#32770";
    Some(if is_dialog { WindowKind::Dialog } else { WindowKind::Normal })
}

pub fn pid(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0; 1024];
        let mut length = buffer.len() as u32;
        let result = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut length);
        let _ = CloseHandle(process);
        result.ok()?;
        Some(String::from_utf16_lossy(&buffer[..length as usize]))
    }
}

/// Windows doesn't let a regular process manage windows of elevated ones
pub fn is_out_of_reach(pid: u32) -> bool {
    fn is_elevated(process: HANDLE) -> windows::core::Result<bool> {
        unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(process, TOKEN_QUERY, &mut token)?;
            let mut elevation = TOKEN_ELEVATION::default();
            let mut length = 0;
            let size = std::mem::size_of::<TOKEN_ELEVATION>() as u32;
            let result =
                GetTokenInformation(token, TokenElevation, Some(&mut elevation as *mut _ as *mut c_void), size, &mut length);
            let _ = CloseHandle(token);
            result.map(|_| elevation.TokenIsElevated != 0)
        }
    }
    unsafe {
        if is_elevated(GetCurrentProcess()).unwrap_or(false) {
            return false;
        }
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return true };
        // The access to the token is denied for elevated processes
        let result = is_elevated(process).unwrap_or(true);
        let _ = CloseHandle(process);
        result
    }
}

/// "Firefox" for C:\...\firefox.exe
fn description(path: &str) -> Option<String> {
    unsafe {
        let path = wide(path);
        let path = PCWSTR(path.as_ptr());
        let size = GetFileVersionInfoSizeW(path, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(path, None, size, data.as_mut_ptr() as _).ok()?;
        let mut value = std::ptr::null_mut();
        let mut length = 0;
        let found = VerQueryValueW(data.as_ptr() as _, w!("\\VarFileInfo\\Translation"), &mut value, &mut length);
        if !found.as_bool() || length < 4 {
            return None;
        }
        let (language, codepage) = (*(value as *const u16), *(value as *const u16).add(1));
        let key = wide(&format!("\\StringFileInfo\\{language:04x}{codepage:04x}\\FileDescription"));
        let found = VerQueryValueW(data.as_ptr() as _, PCWSTR(key.as_ptr()), &mut value, &mut length);
        if !found.as_bool() || length == 0 {
            return None;
        }
        let name = from_wide(std::slice::from_raw_parts(value as *const u16, length as usize));
        Some(name.trim().to_string()).filter(|x| !x.is_empty())
    }
}

/// Windows of UWP apps belong to a system process. The app is behind the child window. None: it isn't there yet
fn uwp_pid(frame: HWND) -> Option<u32> {
    let mut child = None;
    loop {
        child = unsafe { FindWindowExW(Some(frame), child, w!("Windows.UI.Core.CoreWindow"), None) }.ok();
        let child_pid = pid(child?);
        if child_pid != pid(frame) {
            return Some(child_pid);
        }
    }
}

pub fn app(hwnd: HWND) -> Option<App> {
    let is_uwp = class_name(hwnd) == "ApplicationFrameWindow";
    let pid = if is_uwp { uwp_pid(hwnd)? } else { pid(hwnd) };
    let path = process_path(pid)?;
    let file = path.rsplit('\\').next().unwrap_or(&path).to_string();
    let stem = file.strip_suffix(".exe").or(file.strip_suffix(".EXE")).unwrap_or(&file).to_string();
    let name = if is_uwp { Some(title(hwnd)).filter(|x| !x.is_empty()) } else { None };
    let name = name.or_else(|| description(&path)).unwrap_or(stem);
    Some(App { pid, id: file.to_lowercase(), name, path })
}

pub fn root_at(point: Point) -> Option<HWND> {
    unsafe {
        let hwnd = WindowFromPoint(POINT { x: point.x as i32, y: point.y as i32 });
        Some(GetAncestor(hwnd, GA_ROOT)).filter(|x| !x.is_invalid())
    }
}
