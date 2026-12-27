use super::*;
use crate::platform::Monitor;
use std::collections::HashMap;
use windows::core::BOOL;
use windows::Win32::Devices::Display::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::*;

/// "\\.\DISPLAY1" -> (device path, name). The path contains the model and the connector
fn display_names() -> HashMap<String, (String, String)> {
    let mut result = HashMap::new();
    unsafe {
        let (mut paths_count, mut modes_count) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths_count, &mut modes_count).is_err() {
            return result;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); paths_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); modes_count as usize];
        let status = QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut paths_count,
            paths.as_mut_ptr(),
            &mut modes_count,
            modes.as_mut_ptr(),
            None,
        );
        if status.is_err() {
            return result;
        }
        for path in &paths[..paths_count as usize] {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            source.header.size = std::mem::size_of_val(&source) as u32;
            source.header.adapterId = path.sourceInfo.adapterId;
            source.header.id = path.sourceInfo.id;
            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
            target.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            target.header.size = std::mem::size_of_val(&target) as u32;
            target.header.adapterId = path.targetInfo.adapterId;
            target.header.id = path.targetInfo.id;
            if DisplayConfigGetDeviceInfo(&mut source.header) == 0 && DisplayConfigGetDeviceInfo(&mut target.header) == 0 {
                let names = (from_wide(&target.monitorDevicePath), from_wide(&target.monitorFriendlyDeviceName));
                // Mirrored displays share the source. The first one wins
                result.entry(from_wide(&source.viewGdiDeviceName)).or_insert(names);
            }
        }
    }
    result
}

pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn callback(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        unsafe { (*(list.0 as *mut Vec<HMONITOR>)).push(monitor) };
        true.into()
    }
    let mut handles: Vec<HMONITOR> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(callback), LPARAM(&mut handles as *mut _ as isize));
    }
    let names = display_names();
    let mut result: Vec<Monitor> = vec![];
    for handle in handles {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of_val(&info) as u32;
        if !unsafe { GetMonitorInfoW(handle, &mut info.monitorInfo) }.as_bool() {
            continue;
        }
        let device = from_wide(&info.szDevice);
        let (path, name) = names.get(&device).cloned().unwrap_or_default();
        let (mut dpi, mut dpi_y) = (96, 96);
        let _ = unsafe { GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y) };
        let short_device = device.trim_start_matches(r"\\.\").to_string();
        let mut uuid = if path.is_empty() { device } else { path };
        let same = result.iter().filter(|x| x.uuid.split("#dup").next() == Some(&uuid)).count();
        if same > 0 {
            uuid = format!("{uuid}#dup{same}");
        }
        result.push(Monitor {
            uuid,
            name: if name.is_empty() { short_device } else { name },
            rect: window::from_rect(info.monitorInfo.rcMonitor),
            visible_rect: window::from_rect(info.monitorInfo.rcWork),
            is_main: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            scale: dpi as f64 / 96.0,
        });
    }
    result
}
