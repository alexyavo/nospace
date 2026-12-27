//! Reloads the config when the file changes

use super::{push, wide, Event};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};
use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::WaitForSingleObject;

const DEBOUNCE: Duration = Duration::from_millis(200);

/// Only the thread of the current generation watches
static GENERATION: AtomicU32 = AtomicU32::new(0);

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

pub fn watch(path: Option<&Path>) {
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let Some(path) = path.map(PathBuf::from) else { return };
    // Take it here rather than on the thread, otherwise a change in between is lost
    let mut last = stamp(&path);
    std::thread::spawn(move || {
        let Some(dir) = path.parent() else { return };
        let dir = wide(&dir.display().to_string());
        let filter = FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_SIZE;
        let Ok(handle) = (unsafe { FindFirstChangeNotificationW(PCWSTR(dir.as_ptr()), false, filter) }) else { return };
        let is_current = || GENERATION.load(Ordering::SeqCst) == generation;
        while is_current() {
            if unsafe { WaitForSingleObject(handle, 1000) } != WAIT_OBJECT_0 {
                continue;
            }
            // Editors write files in several steps
            std::thread::sleep(DEBOUNCE);
            unsafe {
                let _ = FindNextChangeNotification(handle);
            }
            let now = stamp(&path);
            if now.is_some() && now != last && is_current() {
                last = now;
                push(Event::ConfigChanged);
            }
        }
        unsafe {
            let _ = FindCloseChangeNotification(handle);
        }
    });
}
