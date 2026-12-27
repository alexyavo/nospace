//! The tray icon shows the name of the focused workspace

use super::*;
use crate::tray_model::MenuItem;
use std::cell::RefCell;
use windows::core::{w, PCWSTR};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;

const ID: u32 = 1;

#[derive(Default)]
pub struct Tray {
    /// (text of the icon, tooltip)
    shown: RefCell<Option<(String, String)>>,
}

fn data() -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: main_window(),
        uID: ID,
        ..Default::default()
    }
}

impl Tray {
    pub fn update(&self, text: &str, tooltip: &str) {
        let new = Some((text.to_string(), tooltip.to_string()));
        if *self.shown.borrow() == new {
            return;
        }
        let Some(icon) = draw_icon(text) else { return };
        let mut data = data();
        data.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
        data.uCallbackMessage = WM_TRAY;
        data.hIcon = icon;
        let tip: Vec<u16> = format!("nospace: {tooltip}").encode_utf16().take(data.szTip.len() - 1).collect();
        data.szTip[..tip.len()].copy_from_slice(&tip);
        unsafe {
            // It fails while the taskbar is starting. TaskbarCreated comes later
            if Shell_NotifyIconW(NIM_MODIFY, &data).as_bool() || Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
                *self.shown.borrow_mut() = new;
            }
            let _ = DestroyIcon(icon);
        }
    }

    /// The taskbar has been restarted
    pub fn forget(&self) {
        *self.shown.borrow_mut() = None;
    }

    pub fn remove(&self) {
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &data()) };
    }
}

fn is_taskbar_light() -> bool {
    let mut value = 0u32;
    let mut size = 4;
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let name = w!("SystemUsesLightTheme");
    let pointer = Some(&mut value as *mut _ as _);
    let result = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, pointer, Some(&mut size)) };
    result.is_ok() && value != 0
}

fn draw_icon(text: &str) -> Option<HICON> {
    let mut text: Vec<u16> = text.chars().take(3).collect::<String>().encode_utf16().collect();
    unsafe {
        let size = GetSystemMetrics(SM_CXSMICON).max(16) * 2;
        let dc = CreateCompatibleDC(None);
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = size;
        info.bmiHeader.biHeight = -size;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(dc);
            return None;
        };
        let height = match text.len() {
            0 | 1 => size,
            2 => size * 4 / 5,
            _ => size * 3 / 5,
        };
        let font = CreateFontW(
            height,
            0,
            0,
            0,
            FW_SEMIBOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            0,
            w!("Segoe UI"),
        );
        let (old_bitmap, old_font) = (SelectObject(dc, bitmap.into()), SelectObject(dc, font.into()));
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0xFFFFFF));
        let mut rect = RECT { left: 0, top: 0, right: size, bottom: size };
        DrawTextW(dc, &mut text, &mut rect, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP | DT_NOPREFIX);
        let _ = GdiFlush();
        // GDI knows nothing about transparency: the brightness of the white text becomes the alpha
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (size * size) as usize);
        let color = if is_taskbar_light() { 0 } else { 0xFFFFFF };
        for pixel in pixels {
            let alpha = *pixel & 0xFF;
            // Icons aren't premultiplied
            *pixel = alpha << 24 | color;
        }
        SelectObject(dc, old_bitmap);
        SelectObject(dc, old_font);
        let mask = CreateBitmap(size, size, 1, 1, None);
        let info = ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: bitmap, ..Default::default() };
        let icon = CreateIconIndirect(&info).ok();
        let _ = DeleteObject(mask.into());
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteObject(font.into());
        let _ = DeleteDC(dc);
        icon
    }
}

/// Shows the menu and pushes the event of the selected item. Blocks until the menu is closed
pub fn show_menu(items: Vec<MenuItem>, enabled: bool, has_warnings: bool) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let mut events: Vec<Event> = vec![];
        let mut add = |title: &str, is_checked: bool, event: Option<Event>| {
            let title = wide(&title.replace('&', "&&"));
            let mut flags = MF_STRING;
            if is_checked {
                flags |= MF_CHECKED;
            }
            if event.is_none() {
                flags |= MF_GRAYED;
            }
            events.extend(event);
            let _ = AppendMenuW(menu, flags, events.len(), PCWSTR(title.as_ptr()));
        };
        for item in items {
            match item {
                MenuItem::Text(title) => add(&title, false, None),
                MenuItem::Workspace { name, title, focused } => add(&title, focused, Some(Event::FocusWorkspace(name))),
                MenuItem::Window { id, title, focused } => {
                    add(&format!("      {title}"), focused, Some(Event::FocusWindow(id)))
                }
            }
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let mut add = |title: &str, event: Event| {
            let title = wide(title);
            events.push(event);
            let _ = AppendMenuW(menu, MF_STRING, events.len(), PCWSTR(title.as_ptr()));
        };
        if has_warnings {
            add("The config has warnings. Show them", Event::ReloadConfig);
        }
        add(if enabled { "Disable" } else { "Enable" }, Event::ToggleEnabled);
        add("Open config", Event::OpenConfig);
        add("Reload config", Event::ReloadConfig);
        add("Quit nospace", Event::Quit);

        let point = hooks::cursor();
        // Otherwise, the menu doesn't close on a click outside of it
        let _ = SetForegroundWindow(main_window());
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        let selected = TrackPopupMenu(menu, flags, point.x as i32, point.y as i32, None, main_window(), None).0;
        let _ = DestroyMenu(menu);
        if selected > 0 {
            push(events.swap_remove(selected as usize - 1));
        }
    }
}
