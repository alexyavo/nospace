//! Opens a window for manual and automated tests: test-window <title> [dialog] [min]
//! Prints the window id

use std::sync::OnceLock;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

static MIN_SIZE: OnceLock<i32> = OnceLock::new();

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_DESTROY => PostQuitMessage(0),
            WM_KEYDOWN | WM_SYSKEYDOWN => println!("key {:#x}", wparam.0),
            WM_GETMINMAXINFO if MIN_SIZE.get().is_some() => {
                let size = *MIN_SIZE.get().unwrap();
                (*(lparam.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: size, y: size };
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, message, wparam, lparam)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let title: Vec<u16> = args.get(1).map_or("test", |x| x).encode_utf16().chain([0]).collect();
    let mut style = WS_OVERLAPPEDWINDOW;
    if args.iter().any(|x| x == "dialog") {
        style = WS_CAPTION | WS_SYSMENU;
    }
    if args.iter().any(|x| x == "min") {
        let _ = MIN_SIZE.set(1500);
    }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = w!("nospace-test-window");
        let color = title.iter().map(|x| *x as u32).sum::<u32>() * 0x35_7B1D & 0x7F_7F7F;
        let definition = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            lpszClassName: class,
            hbrBackground: CreateSolidBrush(COLORREF(color)),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap(),
            ..Default::default()
        };
        RegisterClassW(&definition);
        let title = PCWSTR(title.as_ptr());
        let hwnd =
            CreateWindowExW(WINDOW_EX_STYLE(0), class, title, style, 200, 200, 600, 400, None, None, None, None).unwrap();
        println!("{}", hwnd.0 as usize);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}
