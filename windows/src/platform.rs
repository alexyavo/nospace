//! What the window manager needs from the operating system. `win` implements it, tests use a fake

use crate::args::{EventType, VolumeAction};
use crate::config::Mode;
use crate::tree::{App, WindowId};
use crate::util::*;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    /// Identifies the display across reconnections and reboots
    pub uuid: String,
    pub name: String,
    pub rect: Rect,
    /// Without the taskbar
    pub visible_rect: Rect,
    pub is_main: bool,
    /// 1.0 is 96 DPI
    pub scale: f64,
}

impl Monitor {
    pub fn orientation(&self) -> Orientation {
        self.rect.orientation()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowKind {
    /// Gets tiled
    Normal,
    /// Floats
    Dialog,
}

/// A window that nospace can manage
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub id: WindowId,
    pub app: App,
    pub kind: WindowKind,
    pub rect: Rect,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum NativeState {
    #[default]
    Normal,
    Maximized,
    /// Covers the whole monitor
    Fullscreen,
    Minimized,
}

pub trait Platform {
    /// In any order
    fn monitors(&self) -> Vec<Monitor>;
    /// All the windows that exist now. Sorted by their id
    fn windows(&self) -> Vec<Candidate>;
    fn is_alive(&self, id: WindowId) -> bool;
    /// The foreground window, managed or not
    fn foreground(&self) -> Option<WindowId>;
    fn title(&self, id: WindowId) -> String;
    /// The visible frame, without the invisible resize borders
    fn rect(&self, id: WindowId) -> Option<Rect>;
    fn state(&self, id: WindowId) -> NativeState;
    /// Details for `debug-windows`
    fn debug_info(&self, id: WindowId) -> BTreeMap<String, serde_json::Value>;

    /// Moves and resizes the window, and restores it if it is maximized
    fn set_rect(&self, id: WindowId, rect: Rect);
    fn show(&self, id: WindowId);
    /// The window of an invisible workspace. It keeps its position and its taskbar button
    fn hide(&self, id: WindowId);
    /// Gives the window the keyboard focus and raises it
    fn focus(&self, id: WindowId);
    /// Takes the keyboard focus away from all windows
    fn focus_desktop(&self);
    fn set_maximized(&self, id: WindowId, maximized: bool);
    fn minimize(&self, id: WindowId);
    fn unminimize(&self, id: WindowId);
    fn close(&self, id: WindowId);
    fn quit_app(&self, pid: u32);

    fn cursor(&self) -> Point;
    fn set_cursor(&self, p: Point);
    fn is_left_button_down(&self) -> bool;
    fn is_screen_locked(&self) -> bool;

    fn set_volume(&self, action: VolumeAction, gui: bool) -> Res<()>;
    /// Runs a command line in the shell
    fn exec(&self, script: &str, env: &BTreeMap<String, String>);
    fn exec_program(&self, args: &[String], env: &BTreeMap<String, String>);
    /// Doesn't wait until the message is closed
    fn show_message(&self, title: &str, body: &str);

    /// The bindings of the current mode. None: no hotkeys at all
    fn set_bindings(&self, mode: Option<&Mode>);
    fn set_start_at_login(&self, enabled: bool);
    fn set_focus_follows_mouse(&self, enabled: bool);
    /// Watches the file, if there is one, for changes
    fn watch_config(&self, path: Option<&std::path::Path>);
    /// Sends the event to the `subscribe` clients
    fn broadcast(&self, event: EventType, json: serde_json::Value);
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Default)]
    pub struct State {
        pub monitors: Vec<Monitor>,
        pub windows: Vec<Candidate>,
        pub native: BTreeMap<WindowId, NativeState>,
        pub hidden: Vec<WindowId>,
        pub foreground: Option<WindowId>,
        pub cursor: Point,
        pub button_down: bool,
        pub log: Vec<String>,
        pub events: Vec<serde_json::Value>,
    }

    #[derive(Clone, Default)]
    pub struct Fake(pub Rc<RefCell<State>>);

    pub fn monitor(uuid: &str, x: f64, y: f64, w: f64, h: f64) -> Monitor {
        let rect = Rect::new(x, y, w, h);
        Monitor { uuid: uuid.into(), name: uuid.into(), rect, visible_rect: rect, is_main: x == 0.0 && y == 0.0, scale: 1.0 }
    }

    impl Fake {
        fn log(&self, s: String) {
            self.0.borrow_mut().log.push(s);
        }
        pub fn add_window(&self, id: WindowId, app: &str) {
            let app = App { pid: 1000 + app.len() as u32, id: app.into(), name: app.into(), path: String::new() };
            let rect = Rect::new(10.0, 20.0, 300.0, 200.0);
            self.0.borrow_mut().windows.push(Candidate { id, app, kind: WindowKind::Normal, rect });
        }
        pub fn rect_of(&self, id: WindowId) -> Rect {
            self.rect(id).unwrap()
        }
    }

    impl Platform for Fake {
        fn monitors(&self) -> Vec<Monitor> {
            self.0.borrow().monitors.clone()
        }
        fn windows(&self) -> Vec<Candidate> {
            self.0.borrow().windows.clone()
        }
        fn is_alive(&self, id: WindowId) -> bool {
            self.0.borrow().windows.iter().any(|x| x.id == id)
        }
        fn foreground(&self) -> Option<WindowId> {
            self.0.borrow().foreground
        }
        fn title(&self, id: WindowId) -> String {
            format!("title {id}")
        }
        fn rect(&self, id: WindowId) -> Option<Rect> {
            self.0.borrow().windows.iter().find(|x| x.id == id).map(|x| x.rect)
        }
        fn state(&self, id: WindowId) -> NativeState {
            self.0.borrow().native.get(&id).copied().unwrap_or_default()
        }
        fn debug_info(&self, _: WindowId) -> BTreeMap<String, serde_json::Value> {
            BTreeMap::new()
        }
        fn set_rect(&self, id: WindowId, rect: Rect) {
            self.show(id);
            self.0.borrow_mut().native.remove(&id);
            if let Some(w) = self.0.borrow_mut().windows.iter_mut().find(|x| x.id == id) {
                w.rect = rect;
            }
        }
        fn show(&self, id: WindowId) {
            self.0.borrow_mut().hidden.retain(|x| *x != id);
        }
        fn hide(&self, id: WindowId) {
            self.show(id);
            self.0.borrow_mut().hidden.push(id);
        }
        fn focus(&self, id: WindowId) {
            self.0.borrow_mut().foreground = Some(id);
        }
        fn focus_desktop(&self) {
            self.0.borrow_mut().foreground = None;
        }
        fn set_maximized(&self, id: WindowId, maximized: bool) {
            let state = if maximized { NativeState::Maximized } else { NativeState::Normal };
            self.0.borrow_mut().native.insert(id, state);
        }
        fn minimize(&self, id: WindowId) {
            self.0.borrow_mut().native.insert(id, NativeState::Minimized);
        }
        fn unminimize(&self, id: WindowId) {
            self.0.borrow_mut().native.remove(&id);
        }
        fn close(&self, id: WindowId) {
            self.0.borrow_mut().windows.retain(|x| x.id != id);
        }
        fn quit_app(&self, pid: u32) {
            self.log(format!("quit {pid}"));
        }
        fn cursor(&self) -> Point {
            self.0.borrow().cursor
        }
        fn set_cursor(&self, p: Point) {
            self.0.borrow_mut().cursor = p;
        }
        fn is_left_button_down(&self) -> bool {
            self.0.borrow().button_down
        }
        fn is_screen_locked(&self) -> bool {
            false
        }
        fn set_volume(&self, action: VolumeAction, _: bool) -> Res<()> {
            self.log(format!("volume {action:?}"));
            Ok(())
        }
        fn exec(&self, script: &str, _: &BTreeMap<String, String>) {
            self.log(format!("exec {script}"));
        }
        fn exec_program(&self, args: &[String], _: &BTreeMap<String, String>) {
            self.log(format!("exec {}", args.join(" ")));
        }
        fn show_message(&self, title: &str, _: &str) {
            self.log(format!("message {title}"));
        }
        fn set_bindings(&self, _: Option<&Mode>) {}
        fn set_start_at_login(&self, _: bool) {}
        fn set_focus_follows_mouse(&self, _: bool) {}
        fn watch_config(&self, _: Option<&std::path::Path>) {}
        fn broadcast(&self, _: EventType, json: serde_json::Value) {
            self.0.borrow_mut().events.push(json);
        }
    }
}
