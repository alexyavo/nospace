//! Keyboard, mouse and window events.
//!
//! The keyboard hook has its own thread, because Windows drops hooks that are slow to answer: the main thread may be busy
//! with the windows

use super::*;
use crate::config::Mode;
use crate::keys::{scan_code, Modifiers};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicBool;
use std::sync::RwLock;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::*;

/// (modifiers, scan code) -> id of the binding
static BINDINGS: RwLock<Option<HashMap<(u8, u16), String>>> = RwLock::new(None);
static FOCUS_FOLLOWS_MOUSE: AtomicBool = AtomicBool::new(false);
/// The window that is being dragged with the mouse
static DRAGGED: AtomicIsize = AtomicIsize::new(0);
/// Marks our own fake input
const FAKE_INPUT: usize = 0x6E6F7370;
/// An unassigned key code. Menus and Start don't open after it
const DUMMY_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
/// AltGr sends this Ctrl before the right Alt
const ALT_GR_CTRL: u32 = 0x21D;
const REINSTALL_PERIOD: u32 = 5 * 60 * 1000;
const MOUSE_PERIOD: Duration = Duration::from_millis(30);

pub fn set_bindings(mode: Option<&Mode>) {
    let bindings = mode.map(|x| x.values().map(|x| ((x.modifiers.0, scan_code(x.key)), x.id.clone())).collect());
    *BINDINGS.write().unwrap() = bindings;
}

pub fn set_focus_follows_mouse(enabled: bool) {
    FOCUS_FOLLOWS_MOUSE.store(enabled, Ordering::Relaxed);
}

#[derive(Default)]
struct Keyboard {
    /// Keys that are held after they triggered a binding. The app must not see them being released
    swallowed: HashSet<u16>,
    alt_gr: bool,
}

thread_local! {
    static KEYBOARD: RefCell<Keyboard> = RefCell::default();
    static LAST_MOUSE_MOVE: RefCell<Instant> = RefCell::new(Instant::now());
}

fn modifiers() -> u8 {
    let is_down = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(key.0 as i32) } < 0;
    let mut result = 0;
    for (keys, modifier) in [
        ([VK_LMENU, VK_RMENU], Modifiers::ALT),
        ([VK_LCONTROL, VK_RCONTROL], Modifiers::CTRL),
        ([VK_LWIN, VK_RWIN], Modifiers::CMD),
        ([VK_LSHIFT, VK_RSHIFT], Modifiers::SHIFT),
    ] {
        if keys.into_iter().any(is_down) {
            result |= modifier;
        }
    }
    result
}

fn send_dummy_key() {
    let input = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: DUMMY_KEY, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: FAKE_INPUT } },
    };
    let inputs = [input(KEYBD_EVENT_FLAGS(0)), input(KEYEVENTF_KEYUP)];
    unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
}

/// Returns true if the app must not see the key
fn handle_key(state: &mut Keyboard, key: &KBDLLHOOKSTRUCT, is_down: bool) -> bool {
    if key.dwExtraInfo == FAKE_INPUT {
        return false;
    }
    if key.scanCode == ALT_GR_CTRL {
        state.alt_gr = is_down;
        return false;
    }
    let mut scan = key.scanCode as u16 & 0xFF;
    if scan == 0 {
        // Injected by a program that knows only virtual key codes
        scan = unsafe { MapVirtualKeyW(key.vkCode, MAPVK_VK_TO_VSC) } as u16;
    }
    if key.flags.contains(LLKHF_EXTENDED) {
        scan |= 0xE000;
    }
    if !is_down {
        return state.swallowed.remove(&scan);
    }
    if state.swallowed.contains(&scan) {
        return true; // Auto-repeat
    }
    if state.alt_gr {
        return false; // Types a character
    }
    let bindings = BINDINGS.read().unwrap();
    let modifiers = modifiers();
    let Some(id) = bindings.as_ref().and_then(|x| x.get(&(modifiers, scan))) else { return false };
    push(Event::Binding(id.clone()));
    drop(bindings);
    state.swallowed.insert(scan);
    if modifiers & (Modifiers::ALT | Modifiers::CMD) != 0 {
        send_dummy_key();
    }
    true
}

unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let is_down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let key = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            // Sending the dummy key calls the hook recursively
            let is_swallowed = KEYBOARD.with(|x| x.try_borrow_mut().is_ok_and(|mut x| handle_key(&mut x, key, is_down)));
            if is_swallowed {
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }
}

unsafe extern "system" fn input_window(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == WM_INPUT {
        let mut input = RAWINPUT::default();
        let mut size = std::mem::size_of::<RAWINPUT>() as u32;
        let header = std::mem::size_of::<RAWINPUTHEADER>() as u32;
        let handle = HRAWINPUT(lparam.0 as _);
        let read = unsafe { GetRawInputData(handle, RID_INPUT, Some(&mut input as *mut _ as _), &mut size, header) };
        if read != u32::MAX && input.header.dwType == RIM_TYPEMOUSE.0 {
            let mouse = unsafe { input.data.mouse };
            let buttons = unsafe { mouse.Anonymous.Anonymous.usButtonFlags } as u32;
            if buttons & RI_MOUSE_LEFT_BUTTON_UP != 0 {
                push(Event::Click(cursor()));
            }
            if FOCUS_FOLLOWS_MOUSE.load(Ordering::Relaxed) && (mouse.lLastX != 0 || mouse.lLastY != 0) {
                LAST_MOUSE_MOVE.with_borrow_mut(|last| {
                    if last.elapsed() > MOUSE_PERIOD {
                        *last = Instant::now();
                        push(Event::MouseMoved);
                    }
                });
            }
        }
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

pub fn cursor() -> Point {
    let mut point = POINT::default();
    let _ = unsafe { GetCursorPos(&mut point) };
    Point { x: point.x as f64, y: point.y as f64 }
}

pub fn start_input_thread() {
    std::thread::spawn(|| unsafe {
        let module = GetModuleHandleW(None).unwrap().into();
        let install = || SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), Some(module), 0);
        let mut hook = install().ok();

        let class = w!("nospace-input");
        let definition =
            WNDCLASSW { lpfnWndProc: Some(input_window), hInstance: module, lpszClassName: class, ..Default::default() };
        RegisterClassW(&definition);
        let style = WINDOW_EX_STYLE(0);
        let parent = Some(HWND_MESSAGE);
        if let Ok(hwnd) =
            CreateWindowExW(style, class, None, WINDOW_STYLE(0), 0, 0, 0, 0, parent, None, Some(module), None)
        {
            // Generic desktop, mouse
            let device = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
            let _ = RegisterRawInputDevices(&[device], std::mem::size_of::<RAWINPUTDEVICE>() as u32);
        }

        SetTimer(None, 0, REINSTALL_PERIOD, None);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            // Windows removes hooks silently, there is no way to know about it
            if message.message == WM_TIMER && KEYBOARD.with_borrow(|x| x.swallowed.is_empty()) {
                if let Some(hook) = hook.take() {
                    let _ = UnhookWindowsHookEx(hook);
                }
                hook = install().ok();
            }
            DispatchMessageW(&message);
        }
    });
}

unsafe extern "system" fn window_event(
    _: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if event == EVENT_SYSTEM_DESKTOPSWITCH {
        return push(Event::Changed); // The screen is locked or unlocked
    }
    if object != OBJID_WINDOW.0 || child != 0 || hwnd.is_invalid() {
        return;
    }
    let id = to_id(hwnd);
    match event {
        EVENT_SYSTEM_FOREGROUND => push(Event::Foreground(id)),
        EVENT_SYSTEM_MOVESIZESTART => {
            DRAGGED.store(id as isize, Ordering::Relaxed);
            push(Event::DragStart(id));
        }
        EVENT_SYSTEM_MOVESIZEEND => {
            DRAGGED.store(0, Ordering::Relaxed);
            push(Event::DragEnd);
        }
        EVENT_OBJECT_LOCATIONCHANGE => push(Event::Location(id)),
        // Child windows also send these
        _ if event == EVENT_OBJECT_DESTROY || unsafe { GetAncestor(hwnd, GA_ROOT) } == hwnd => push(Event::Changed),
        _ => {}
    }
}

pub fn is_dragged(id: WindowId) -> bool {
    DRAGGED.load(Ordering::Relaxed) == id as isize
}

/// The events are delivered through the message loop of the calling thread
pub fn listen_to_windows() {
    for (first, last) in [
        (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
        (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND),
        (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
        (EVENT_SYSTEM_DESKTOPSWITCH, EVENT_SYSTEM_DESKTOPSWITCH),
        (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
        (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_NAMECHANGE),
        (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
    ] {
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        unsafe { SetWinEventHook(first, last, None, Some(window_event), 0, 0, flags) };
    }
}
