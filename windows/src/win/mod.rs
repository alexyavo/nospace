//! The Windows side: everything that `platform::Platform` asks for, and the events

pub mod app;
pub mod audio;
pub mod cloak;
pub mod exec;
pub mod hooks;
pub mod monitors;
pub mod native;
pub mod server;
pub mod tray;
pub mod watch;
pub mod window;

use crate::commands::Output;
use crate::protocol::Request;
use crate::tree::WindowId;
use crate::util::Point;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{mpsc, Mutex};
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Everything that the main thread reacts to. Callbacks and other threads only push events, therefore the window
/// manager is never entered recursively
pub enum Event {
    /// The id of a binding
    Binding(String),
    Request(Request, mpsc::Sender<Output>),
    Subscribe { events: Vec<crate::args::EventType>, send_initial: bool, sender: mpsc::Sender<String> },
    /// Something has happened to the windows or the monitors
    Changed,
    Foreground(WindowId),
    /// A window has moved, was resized, maximized or restored
    Location(WindowId),
    DragStart(WindowId),
    DragEnd,
    Click(Point),
    MouseMoved,
    ConfigChanged,
    ShowMenu,
    TaskbarCreated,
    FocusWorkspace(String),
    FocusWindow(WindowId),
    ToggleEnabled,
    ReloadConfig,
    OpenConfig,
    Quit,
}

static QUEUE: Mutex<VecDeque<Event>> = Mutex::new(VecDeque::new());
/// The hidden window of the main thread
static MAIN_WINDOW: AtomicIsize = AtomicIsize::new(0);
pub const WM_WAKE_UP: u32 = WM_APP + 1;
pub const WM_TRAY: u32 = WM_APP + 2;

pub fn push(event: Event) {
    let mut queue = QUEUE.lock().unwrap();
    // Location changes come in hundreds
    let is_duplicate = match (&event, queue.back()) {
        (Event::Location(a), Some(Event::Location(b))) => a == b,
        (Event::Changed, Some(Event::Changed)) | (Event::MouseMoved, Some(Event::MouseMoved)) => true,
        _ => false,
    };
    if is_duplicate {
        return;
    }
    queue.push_back(event);
    drop(queue);
    unsafe {
        let _ = PostMessageW(Some(main_window()), WM_WAKE_UP, WPARAM(0), LPARAM(0));
    }
}

pub fn pop() -> Option<Event> {
    QUEUE.lock().unwrap().pop_front()
}

pub fn main_window() -> HWND {
    HWND(MAIN_WINDOW.load(Ordering::Relaxed) as _)
}

pub fn set_main_window(hwnd: HWND) {
    MAIN_WINDOW.store(hwnd.0 as isize, Ordering::Relaxed);
}

pub fn to_hwnd(id: WindowId) -> HWND {
    HWND(id as usize as _)
}

pub fn to_id(hwnd: HWND) -> WindowId {
    hwnd.0 as usize as WindowId
}

/// Null-terminated UTF-16
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn from_wide(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|x| *x == 0).unwrap_or(s.len())])
}
