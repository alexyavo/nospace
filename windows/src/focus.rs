//! What is focused. Port of focus.swift, focusCache.swift and WindowLaunch.swift

use crate::args::EventType;
use crate::commands::Env;
use crate::tree::*;
use crate::wm::Wm;
use serde_json::json;
use std::time::{Duration, Instant};

/// The current focus. Don't keep it: windows move between workspaces
#[derive(Clone, Debug, PartialEq)]
pub struct Focus {
    pub window: Option<NodeId>,
    pub workspace: String,
}

/// A remembered focus. The window may be gone or on another workspace by now
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrozenFocus {
    pub window: Option<WindowId>,
    pub workspace: String,
    /// Only for on-focused-monitor-changed
    pub monitor: usize,
}

/// `exec-and-forget --new-window`: the next window of the app opens on this workspace
pub struct PendingLaunch {
    pub workspace: String,
    pub expires_at: Instant,
    pub window: Option<WindowId>,
}

const LAUNCH_TIMEOUT: Duration = Duration::from_secs(5);
/// Windows focuses the window of a just launched app before or shortly after it's detected
const PLACED_AWAY_GRACE_PERIOD: Duration = Duration::from_secs(3);

impl Wm {
    pub fn focus(&self) -> Focus {
        self.live(&self.focused)
    }

    fn live(&self, frozen: &FrozenFocus) -> Focus {
        // If the window and the workspace have become separated, prefer the workspace
        let window = frozen.window.and_then(|x| self.window_node(x)).and_then(|x| self.window_focus(x));
        window.filter(|x| x.workspace == frozen.workspace).unwrap_or_else(|| self.workspace_focus(&frozen.workspace))
    }

    pub fn freeze_focus(&self, focus: &Focus) -> FrozenFocus {
        FrozenFocus {
            window: focus.window.map(|x| self.tree.win(x).id),
            workspace: focus.workspace.clone(),
            monitor: self.monitor_number(&self.workspace_monitor(&focus.workspace).uuid),
        }
    }

    pub fn window_focus(&self, window: NodeId) -> Option<Focus> {
        self.workspace_of(window).map(|workspace| Focus { window: Some(window), workspace })
    }

    pub fn workspace_focus(&self, name: &str) -> Focus {
        let node = self.find_workspace(name);
        // The most recent child may be an empty container
        let window = node.and_then(|x| self.tree.mru_window(x).or(self.tree.leaves(x).first().copied()));
        Focus { window, workspace: name.into() }
    }

    pub fn prev_focus(&self) -> Option<Focus> {
        self.prev_focus.as_ref().map(|x| self.live(x)).filter(|x| *x != self.focus())
    }

    pub fn set_focus(&mut self, new: Focus) -> bool {
        self.workspace(&new.workspace);
        let frozen = self.freeze_focus(&new);
        if self.focused == frozen {
            return true;
        }
        self.pending_launches.clear();
        let old = self.focus();
        if let Some(window) = old.window.filter(|_| old.workspace != new.workspace) {
            self.tree.mark_mru(window);
        }
        self.focused = frozen;
        let monitor = self.workspace_monitor(&new.workspace).uuid.clone();
        let result = self.set_active_workspace(&monitor, &new.workspace);
        if let Some(window) = new.window {
            self.tree.mark_mru(window);
        }
        result
    }

    /// Fails if the window is minimized
    pub fn focus_window(&mut self, window: NodeId) -> bool {
        self.window_focus(window).is_some_and(|x| self.set_focus(x))
    }

    pub fn focus_workspace(&mut self, name: &str) -> bool {
        self.set_focus(self.workspace_focus(name))
    }

    /// Makes the operating system agree with the focus
    pub fn native_focus(&mut self) {
        match self.focus().window {
            Some(window) => {
                let id = self.tree.win(window).id;
                self.platform.focus(id);
            }
            // Otherwise, a hidden window would keep receiving the keystrokes
            None => self.platform.focus_desktop(),
        }
    }

    /// Runs the callbacks if the focus has changed since the last call
    pub fn check_focus_callbacks(&mut self) {
        if self.is_startup {
            return;
        }
        let focus = self.focus();
        let frozen = self.freeze_focus(&focus);
        let last = std::mem::replace(&mut self.last_known_focus, frozen.clone());
        if frozen == last {
            return;
        }
        self.prev_focus = Some(last.clone());
        let workspace_changed = frozen.workspace != last.workspace;
        if workspace_changed {
            self.prev_workspace = Some((last.workspace.clone(), Instant::now()));
        }
        if self.focus_callback_guard {
            return;
        }
        self.focus_callback_guard = true;
        self.on_focus_changed(&Env::default(), &focus);
        if workspace_changed {
            self.on_workspace_changed(&last.workspace, &focus);
        }
        if frozen.monitor != last.monitor {
            self.on_focused_monitor_changed(&Env::default(), &focus);
        }
        self.focus_callback_guard = false;
    }

    pub fn on_focus_changed(&mut self, env: &Env, focus: &Focus) -> i32 {
        let window = focus.window.map(|x| self.tree.win(x).id);
        self.platform.broadcast(EventType::FocusChanged, json!({ "windowId": window, "workspace": focus.workspace }));
        let script = self.config.on_focus_changed.clone();
        self.run_script(&script, &env.with_focus(self, focus), "").exit_code
    }

    pub fn on_focused_monitor_changed(&mut self, env: &Env, focus: &Focus) -> i32 {
        let monitor = self.monitor_number(&self.workspace_monitor(&focus.workspace).uuid);
        let json = json!({ "workspace": focus.workspace, "monitorId": monitor });
        self.platform.broadcast(EventType::FocusedMonitorChanged, json);
        let script = self.config.on_focused_monitor_changed.clone();
        self.run_script(&script, &env.with_focus(self, focus), "").exit_code
    }

    fn on_workspace_changed(&mut self, prev: &str, focus: &Focus) {
        let json = json!({ "workspace": focus.workspace, "prevWorkspace": prev });
        self.platform.broadcast(EventType::WorkspaceChanged, json);
        if !self.config.exec_on_workspace_change.is_empty() {
            let mut env = Env::default().with_focus(self, focus).exec_env(&self.config.exec_env);
            env.insert("AEROSPACE_FOCUSED_WORKSPACE".into(), focus.workspace.clone());
            env.insert("AEROSPACE_PREV_WORKSPACE".into(), prev.into());
            self.platform.exec_program(&self.config.exec_on_workspace_change, &env);
        }
    }

    // ---- Following the operating system

    /// Follows the focus changes that nospace hasn't made itself: clicks, Alt+Tab, new windows
    pub fn update_focus_cache(&mut self) {
        let native = self.platform.foreground().and_then(|x| self.window_node(x));
        let native_id = native.map(|x| self.tree.win(x).id);
        if native.is_some_and(|x| self.is_ignored_during_launch(x)) {
            return;
        }
        if native_id != self.last_known_native_focus {
            if let Some(native) = native {
                self.follow_native_focus(native);
            }
            self.last_known_native_focus = native_id;
        }
    }

    fn follow_native_focus(&mut self, native: NodeId) {
        self.placed_away.retain(|_, at| at.elapsed() < PLACED_AWAY_GRACE_PERIOD);
        let id = self.tree.win(native).id;
        // Otherwise, launching an app would switch to the workspace that its window was placed on
        if self.placed_away.contains_key(&id) && self.workspace_of(native).as_ref() != Some(&self.focused.workspace) {
            self.native_focus();
        } else {
            self.focus_window(native);
        }
    }

    pub fn remember_if_placed_away(&mut self, window: NodeId) {
        if !self.is_startup && self.workspace_of(window).as_ref() != Some(&self.focused.workspace) {
            self.placed_away.insert(self.tree.win(window).id, Instant::now());
        }
    }

    // ---- exec-and-forget --new-window

    pub fn begin_window_launch(&mut self, app: &str) {
        let workspace = self.focus().workspace;
        let launch = PendingLaunch { workspace, expires_at: Instant::now() + LAUNCH_TIMEOUT, window: None };
        self.pending_launches.insert(app.to_lowercase(), launch);
    }

    fn pending_launch(&mut self, app: &str) -> Option<&mut PendingLaunch> {
        self.pending_launches.retain(|_, x| Instant::now() < x.expires_at);
        self.pending_launches.get_mut(app)
    }

    /// The workspace for a just created window, if it was launched with --new-window
    pub fn workspace_for_launch(&mut self, app: &str, window: WindowId) -> Option<String> {
        let launch = self.pending_launch(app).filter(|x| x.window.is_none())?;
        launch.window = Some(window);
        Some(launch.workspace.clone())
    }

    /// Some apps leave their old window focused even after they have created the new one
    pub fn finish_window_launch(&mut self, window: NodeId) {
        let (id, app) = (self.tree.win(window).id, self.tree.win(window).app.id.clone());
        let Some(launch) = self.pending_launch(&app).filter(|x| x.window == Some(id)) else { return };
        let workspace = launch.workspace.clone();
        if self.tree.workspace_name(window) != Some(&workspace) {
            self.pending_launches.remove(&app);
            self.native_focus();
            return;
        }
        // Changing the focus forgets the launches
        let launch = self.pending_launches.remove(&app).unwrap();
        if self.focus_window(window) {
            self.pending_launches.insert(app, launch);
            self.native_focus();
        }
    }

    fn is_ignored_during_launch(&mut self, window: NodeId) -> bool {
        let (id, app) = (self.tree.win(window).id, self.tree.win(window).app.id.clone());
        match self.pending_launch(&app).map(|x| x.window) {
            None => false,
            Some(launched) if launched == Some(id) => {
                self.pending_launches.remove(&app);
                false
            }
            Some(_) => true,
        }
    }
}
