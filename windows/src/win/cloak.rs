//! Hides windows without moving or minimizing them: the shell stops drawing the window, but it keeps its position and its
//! taskbar button. That's how virtual desktops work. The COM interfaces are undocumented, but they haven't changed since
//! Windows 10 1809. They are called through raw vtables

use std::cell::RefCell;
use std::ffi::c_void;
use windows::core::{Interface, GUID, HRESULT};
use windows::Win32::Foundation::{E_FAIL, HWND};
use windows::Win32::System::Com::*;

const CLSID_IMMERSIVE_SHELL: GUID = GUID::from_u128(0xC2F03A33_21F5_47FA_B4BB_156362A2F239);
const IID_APPLICATION_VIEW_COLLECTION: GUID = GUID::from_u128(0x1841C6D7_4F9D_42C0_AF41_8747538F10E5);

/// Indices in the vtables
const RELEASE: usize = 2;
const GET_VIEW_FOR_HWND: usize = 6;
const SET_CLOAK: usize = 12;

struct Object(*mut c_void);

impl Object {
    unsafe fn method(&self, index: usize) -> *const c_void {
        unsafe { *(*(self.0 as *const *const *const c_void)).add(index) }
    }
}

impl Drop for Object {
    fn drop(&mut self) {
        unsafe {
            let release: extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(self.method(RELEASE));
            release(self.0);
        }
    }
}

thread_local! {
    static VIEWS: RefCell<Option<Object>> = const { RefCell::new(None) };
}

fn connect() -> windows::core::Result<Object> {
    unsafe {
        let shell: IServiceProvider = CoCreateInstance(&CLSID_IMMERSIVE_SHELL, None, CLSCTX_LOCAL_SERVER)?;
        let mut views = std::ptr::null_mut();
        let query = Interface::vtable(&shell).QueryService;
        query(shell.as_raw(), &IID_APPLICATION_VIEW_COLLECTION, &IID_APPLICATION_VIEW_COLLECTION, &mut views).ok()?;
        Ok(Object(views))
    }
}

fn try_cloak(views: &Object, hwnd: HWND, cloak: bool) -> windows::core::Result<()> {
    type GetViewForHwnd = extern "system" fn(*mut c_void, HWND, *mut *mut c_void) -> HRESULT;
    type SetCloak = extern "system" fn(*mut c_void, u32, i32) -> HRESULT;
    unsafe {
        let get: GetViewForHwnd = std::mem::transmute(views.method(GET_VIEW_FOR_HWND));
        let mut view = std::ptr::null_mut();
        get(views.0, hwnd, &mut view).ok()?;
        if view.is_null() {
            return Err(E_FAIL.into());
        }
        let view = Object(view);
        let set: SetCloak = std::mem::transmute(view.method(SET_CLOAK));
        set(view.0, 1, if cloak { 2 } else { 0 }).ok()
    }
}

/// Returns false if it's impossible. COM must be initialized on the thread
pub fn set_cloak(hwnd: HWND, cloak: bool) -> bool {
    VIEWS.with_borrow_mut(|views| {
        if let Some(it) = views {
            if try_cloak(it, hwnd, cloak).is_ok() {
                return true;
            }
        }
        // Explorer may have been restarted
        *views = connect().ok();
        views.as_ref().is_some_and(|x| try_cloak(x, hwnd, cloak).is_ok())
    })
}
