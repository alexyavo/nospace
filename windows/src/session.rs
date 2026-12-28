//! Keeps the model and the operating system in sync. Port of refresh.swift, MacWindow.swift and normalizeLayoutReason.swift

use crate::args::{Cmd, Command, EventType, LayoutDescription};
use crate::commands::{Env, Io, Output};
use crate::config::*;
use crate::format::pretty_json;
use crate::platform::*;
use crate::tree::*;
use crate::util::*;
use crate::wm::Wm;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// `debug-windows` recording
#[derive(Default)]
pub enum DebugWindows {
    #[default]
    Off,
    Recording(Vec<(WindowId, String)>),
    Aborted,
}

pub const DEBUG_WINDOWS_LIMIT: usize = 10;
const IGNORE_MAXIMIZE: Duration = Duration::from_secs(2);

impl Wm {
    /// Call after anything has happened to windows or displays
    pub fn refresh(&mut self) {
        if !self.enabled || self.platform.is_screen_locked() {
            return;
        }
        self.sync_windows();
        self.gc_monitors();
        self.sync_native_states();
        self.record_debug_info();
        self.update_focus_cache();
        self.refresh_model();
        self.layout_workspaces();
    }

    /// Runs the body, e.g. commands, and applies the changes to the windows
    pub fn session<T>(&mut self, body: impl FnOnce(&mut Wm) -> T) -> T {
        if self.enabled {
            self.update_focus_cache();
        }
        let before = self.focus();
        self.refresh_model();
        let result = body(self);
        self.refresh_model();
        self.layout_workspaces();
        if self.enabled && self.focus() != before {
            self.native_focus();
        }
        result
    }

    pub fn refresh_model(&mut self) {
        self.gc_workspaces();
        self.check_focus_callbacks();
        for name in self.workspace_names() {
            if let Some(root) = self.existing_root(&name) {
                self.tree.normalize(root, self.config.flatten_containers, self.config.opposite_orientation);
            }
        }
    }

    pub fn existing_root(&self, name: &str) -> Option<NodeId> {
        self.tree.children(self.find_workspace(name)?).iter().copied().find(|x| self.tree.is_tiling(*x))
    }

    /// The very first refresh
    pub fn startup(&mut self, state: Option<crate::frozen::PersistentState>, session: &str) {
        self.is_startup = true;
        self.sync_windows();
        self.sync_native_states();
        if !state.is_some_and(|x| self.restore_state(x, session)) {
            if let Some(window) = self.platform.foreground().and_then(|x| self.window_node(x)) {
                self.focus_window(window);
            }
            for name in self.workspace_names() {
                if let Some(root) = self.existing_root(&name).filter(|x| self.tree.children(*x).len() > 3) {
                    self.tree.set_layout(root, Layout::Accordion);
                }
            }
        }
        self.refresh_model();
        let script = self.config.after_startup.clone();
        self.run_script(&script, &Env::default(), "");
        self.is_startup = false;
        self.last_known_focus = self.freeze_focus(&self.focus());
        self.refresh_model();
        self.layout_workspaces();
        self.native_focus();
        self.last_known_native_focus = self.platform.foreground();
    }

    // ---- Windows appear and disappear

    fn sync_windows(&mut self) {
        let candidates = self.platform.windows();
        for window in self.tree.all_windows() {
            let id = self.tree.win(window).id;
            if !candidates.iter().any(|x| x.id == id) {
                self.forget_window(window);
            }
        }
        for candidate in candidates {
            match self.window_node(candidate.id) {
                None => self.register_window(candidate),
                Some(window) if candidate.kind == WindowKind::Normal => self.not_a_dialog(window),
                Some(_) => {}
            }
        }
    }

    /// A borderless fullscreen window looks like a dialog. It must get tiled when it leaves the fullscreen
    fn not_a_dialog(&mut self, window: NodeId) {
        let is_fullscreen = self.tree.parent_kind(window) == Some(ContainerKind::Fullscreen);
        let win = self.tree.win_mut(window);
        if win.dialog {
            win.dialog = false;
            if is_fullscreen && win.prev_parent == Some(ContainerKind::Floating) {
                win.prev_parent = Some(ContainerKind::Tiling);
            }
        }
    }

    /// Otherwise a new window would be tiled as if it was alone. Fullscreen videos and games are left alone
    fn tile_maximized_windows(&mut self, workspace: &str) {
        let container = self.fullscreen(workspace);
        for window in self.tree.children(container).to_vec() {
            let win = self.tree.win(window);
            let id = win.id;
            if win.prev_parent != Some(ContainerKind::Floating) && self.platform.state(id) == NativeState::Maximized {
                self.tree.win_mut(window).prev_parent = None;
                self.relayout_window(window, workspace, true);
                self.ignored_maximize.insert(id, Instant::now());
            }
        }
    }

    pub fn forget_window(&mut self, window: NodeId) {
        self.remember_closed_windows();
        let id = self.tree.win(window).id;
        let workspace = self.workspace_of(window);
        let was_focused = self.focus().window == Some(window);
        // Windows focuses another window before we know that this one is closed
        let was_just_focused = self.prev_focus.as_ref().is_some_and(|x| x.window == Some(id))
            && self.prev_workspace.as_ref().is_some_and(|x| x.1.elapsed() < Duration::from_secs(1));
        self.tree.delete(window);
        self.placed_away.remove(&id);
        self.ignored_maximize.remove(&id);
        if self.drag.is_some_and(|x| x.0 == id) {
            self.drag = None;
            self.manipulated_window = None;
        }
        if let Some(workspace) = workspace.filter(|_| was_focused || was_just_focused) {
            self.keep_focus_on(&workspace);
        }
    }

    /// The focused window has disappeared. Stay on the workspace, whatever Windows has focused instead
    fn keep_focus_on(&mut self, workspace: &str) {
        self.focus_workspace(workspace);
        self.last_known_native_focus = self.platform.foreground().filter(|x| self.window_node(*x).is_some());
        self.native_focus();
    }

    fn register_window(&mut self, candidate: Candidate) {
        let Candidate { id, app, kind, rect } = candidate;
        let launched_on = self.workspace_for_launch(&app.id, id);
        let workspace = if self.is_startup {
            let monitor = self.monitor_at(rect.center()).uuid.clone();
            self.active_workspace(&monitor)
        } else {
            launched_on.unwrap_or_else(|| self.focused.workspace.clone())
        };
        if kind == WindowKind::Normal && !self.is_startup {
            self.tile_maximized_windows(&workspace);
        }
        let window = Window {
            id,
            app,
            dialog: kind == WindowKind::Dialog,
            fullscreen: false,
            no_outer_gaps: false,
            last_floating_size: Some((rect.w, rect.h)),
            prev_parent: None,
        };
        let node = self.tree.create(Kind::Window(window));
        self.relayout_window(node, &workspace, false);
        self.ignored_maximize.insert(id, Instant::now());
        if !self.restore_closed_windows(id) {
            self.run_on_window_detected(node);
        }
        self.finish_window_launch(node);
    }

    /// Puts the window to the default place on the workspace
    pub fn relayout_window(&mut self, window: NodeId, workspace: &str, force_tile: bool) {
        if self.tree.win(window).dialog && !force_tile {
            return self.bind_as_floating(window, workspace);
        }
        self.tree.unbind(window);
        let mru = self.find_workspace(workspace).and_then(|x| self.tree.mru_window(x));
        match mru.and_then(|x| Some((self.tree.tiling_parent(x)?, self.tree.index(x) + 1))) {
            Some((parent, index)) => self.tree.bind(window, parent, WEIGHT_AUTO, index),
            None => {
                let root = self.root(workspace);
                self.tree.bind(window, root, WEIGHT_AUTO, LAST)
            }
        };
    }

    fn run_on_window_detected(&mut self, window: NodeId) {
        let env = Env::window(self.tree.win(window).id);
        let layout = self.next_window_layout.take();
        let apply = |wm: &mut Wm, layout: LayoutDescription| {
            let cmd = Cmd::Layout { toggle_between: vec![layout], root: false, fail_if_noop: false, for_next_detected: false };
            let command = Command { raw: vec![], window_id: None, workspace: None, stdin: None, cmd };
            wm.run_command(&command, &env, &mut Io::default());
        };
        // Before the rules, so that they see it, and after them, because they may change the layout
        if let Some(layout) = layout {
            apply(self, layout);
        }
        self.on_window_detected(&Env::default(), &mut Io::default(), window);
        if let Some(layout) = layout {
            apply(self, layout);
        }
        self.remember_if_placed_away(window);
    }

    pub fn on_window_detected(&mut self, env: &Env, io: &mut Io, window: NodeId) -> i32 {
        let win = self.tree.win(window).clone();
        let env = Env { window_id: Some(win.id), ..env.clone() };
        let env = Env { workspace: None, ..env };
        let json = json!({
            "windowId": win.id,
            "workspace": self.workspace_of(window),
            "appBundleId": win.app.id,
            "appName": win.app.name,
        });
        self.platform.broadcast(EventType::WindowDetected, json);
        let mut exit_code = 0;
        for callback in self.config.on_window_detected.clone() {
            if self.callback_matches(&callback.matcher, window, &env) {
                exit_code = self.run_shell(&callback.run, &env, io);
                if !callback.check_further_callbacks {
                    break;
                }
            }
        }
        exit_code
    }

    fn callback_matches(&mut self, matcher: &Matcher, window: NodeId, env: &Env) -> bool {
        match matcher {
            Matcher::Command(script) => self.run_script(script, env, "").exit_code == 0,
            Matcher::Legacy(matcher) => {
                let win = self.tree.win(window);
                matcher.during_startup.is_none_or(|x| x == self.is_startup)
                    && matcher.window_title.as_ref().is_none_or(|x| x.matches(&self.platform.title(win.id)))
                    && matcher.app_id.as_ref().is_none_or(|x| x.eq_ignore_ascii_case(&win.app.id))
                    && matcher.app_name.as_ref().is_none_or(|x| x.matches(&win.app.name))
                    && matcher.workspace.as_ref().is_none_or(|x| self.workspace_of(window).as_ref() == Some(x))
            }
        }
    }

    // ---- Minimized, maximized and fullscreen windows

    fn sync_native_states(&mut self) {
        self.ignored_maximize.retain(|_, at| at.elapsed() < IGNORE_MAXIMIZE);
        let mut lost_focus = None;
        for window in self.tree.all_windows() {
            let state = self.native_state(window);
            let parent = self.tree.parent_kind(window);
            let target = match state {
                NativeState::Minimized => Some(ContainerKind::Minimized),
                NativeState::Maximized | NativeState::Fullscreen => Some(ContainerKind::Fullscreen),
                NativeState::Normal => None,
            };
            let is_special = matches!(parent, Some(ContainerKind::Minimized | ContainerKind::Fullscreen));
            if target == parent || target.is_none() && !is_special {
                continue;
            }
            let workspace = self.workspace_of(window);
            match target {
                Some(target) => {
                    if !is_special {
                        self.tree.win_mut(window).prev_parent = parent;
                    }
                    if target == ContainerKind::Minimized && self.focus().window == Some(window) {
                        lost_focus = workspace.clone();
                    }
                    let container = match target {
                        ContainerKind::Minimized => self.minimized,
                        _ => self.fullscreen(&workspace.unwrap_or(self.focused.workspace.clone())),
                    };
                    self.tree.bind(window, container, 1.0, LAST);
                }
                None => self.leave_native_state(window, &workspace.unwrap_or(self.focused.workspace.clone())),
            }
        }
        if let Some(workspace) = lost_focus {
            self.keep_focus_on(&workspace);
        }
    }

    fn native_state(&self, window: NodeId) -> NativeState {
        let win = self.tree.win(window);
        match self.platform.state(win.id) {
            NativeState::Maximized if self.ignored_maximize.contains_key(&win.id) => NativeState::Normal,
            // Tiling windows cover the whole monitor if there are no gaps and no taskbar
            NativeState::Fullscreen if win.fullscreen => NativeState::Normal,
            NativeState::Fullscreen => {
                let physical = self.tree.node(window).physical;
                let is_tile = physical.is_some_and(|x| self.monitors.iter().any(|m| m.rect == x));
                if is_tile { NativeState::Normal } else { NativeState::Fullscreen }
            }
            it => it,
        }
    }

    pub fn leave_native_state(&mut self, window: NodeId, workspace: &str) {
        match self.tree.win_mut(window).prev_parent.take() {
            Some(ContainerKind::Floating) => self.bind_as_floating(window, workspace),
            Some(ContainerKind::Tiling) => self.relayout_window(window, workspace, true),
            _ => self.relayout_window(window, workspace, false),
        }
    }

    // ---- Modes and the config

    pub fn activate_mode(&mut self, mode: Option<&str>) {
        self.platform.set_bindings(mode.map(|x| self.config.modes.get(x)).unwrap_or(None).filter(|_| self.enabled));
        let mode = mode.map(String::from);
        if self.mode != mode {
            self.mode = mode;
            self.platform.broadcast(EventType::ModeChanged, json!({ "mode": self.mode }));
            let script = self.config.on_mode_changed.clone();
            self.run_script(&script, &Env::default(), "");
        }
    }

    /// `id` is the key of the binding in the current mode
    pub fn trigger_binding(&mut self, id: &str) {
        let Some(mode) = self.mode.clone().filter(|_| self.enabled) else { return };
        let Some(binding) = self.config.modes.get(&mode).and_then(|x| x.get(id)).cloned() else { return };
        self.platform.broadcast(EventType::BindingTriggered, json!({ "mode": mode, "binding": binding.notation }));
        self.session(|wm| wm.run_script(&binding.commands, &Env::default(), ""));
    }

    /// The file and its content
    fn read_config(&self) -> (Option<PathBuf>, ParsedConfig) {
        let path = match &self.forced_config_path {
            Some(it) => it.clone(),
            None => match find_config() {
                Ok(Some(it)) => it,
                Ok(None) => return (None, ParsedConfig { config: Config::built_in(), ..Default::default() }),
                Err(message) => return (None, ParsedConfig::fatal(message)),
            },
        };
        let parsed = match std::fs::read_to_string(&path) {
            Ok(text) => parse_config(text.trim_start_matches('\u{feff}')),
            Err(e) => ParsedConfig::fatal(format!("Can't read '{}': {e}", path.display())),
        };
        (Some(path), parsed)
    }

    pub fn reload_config(&mut self, no_gui: bool, dry_run: bool, warnings_as_errors: bool) -> Output {
        let (path, parsed) = self.read_config();
        let ParsedConfig { config, mut errors, mut warnings, fatal } = parsed;
        let has_warnings = !warnings.is_empty();
        let shown_path = path.as_ref().map_or("the built-in config".into(), |x| format!("'{}'", x.display()));
        let lines = [errors.clone(), warnings.clone()].concat().join("\n\n");
        if !no_gui {
            let (e, w) = (errors.len(), warnings.len());
            if e > 0 {
                let header = format!("Failed to parse {shown_path}. {e} error(s). {w} warning(s)");
                self.platform.show_message("nospace Config Error", &format!("{header}\n\n{lines}"));
            } else if warnings_as_errors && w > 0 {
                let header = format!("Parsed {shown_path} with {w} warning(s). Feel free to close this window.");
                self.platform.show_message("nospace Config Warning", &format!("{header}\n\n{lines}"));
            }
        }
        if !fatal && !dry_run {
            self.config = config;
            self.config_path = path;
            self.config_warnings = has_warnings;
            let mode = self.mode.clone();
            self.activate_mode(mode.as_deref());
            self.platform.set_start_at_login(self.config.start_at_login);
            self.platform.set_focus_follows_mouse(self.config.focus_follows_mouse);
        }
        // Watch even a broken config, so that it's reloaded once it's fixed
        if !dry_run {
            let watched = self.config_path.clone().filter(|_| self.config.auto_reload);
            self.platform.watch_config(watched.as_deref());
        }
        if warnings_as_errors {
            errors.append(&mut warnings);
        }
        let lines = |x: Vec<String>| if x.is_empty() { vec![] } else { vec![x.join("\n\n")] };
        Output { exit_code: if errors.is_empty() { 0 } else { 2 }, stdout: lines(errors), stderr: lines(warnings) }
    }

    // ---- debug-windows

    fn record_debug_info(&mut self) {
        if matches!(self.debug_windows, DebugWindows::Recording(_)) {
            if let Some(window) = self.platform.foreground().and_then(|x| self.window_node(x)) {
                self.record_window(window);
            }
        }
    }

    pub fn record_window(&mut self, window: NodeId) {
        let id = self.tree.win(window).id;
        match &self.debug_windows {
            DebugWindows::Recording(log) if log.iter().any(|x| x.0 == id) => return,
            DebugWindows::Recording(log) if log.len() > DEBUG_WINDOWS_LIMIT => {
                self.debug_windows = DebugWindows::Aborted;
                return;
            }
            DebugWindows::Recording(_) => {}
            _ => return,
        }
        let info = self.window_debug_info(window);
        if let DebugWindows::Recording(log) = &mut self.debug_windows {
            log.push((id, info));
        }
    }

    pub fn window_debug_info(&mut self, window: NodeId) -> String {
        let win = self.tree.win(window).clone();
        let mut info: BTreeMap<String, Value> = self.platform.debug_info(win.id);
        let mut add = |key: &str, value: Value| info.insert(format!("Nospace.{key}"), value);
        add("windowId", win.id.into());
        add("title", self.platform.title(win.id).into());
        add("workspace", self.workspace_of(window).into());
        add("treeNodeParent", format!("{:?}", self.tree.parent_kind(window)).into());
        add("windowType", if win.dialog { "dialog" } else { "window" }.into());
        add("nativeState", format!("{:?}", self.platform.state(win.id)).into());
        add("App.appBundleId", win.app.id.clone().into());
        add("App.name", win.app.name.clone().into());
        add("App.pid", win.app.pid.into());
        add("App.execPath", win.app.path.clone().into());
        let env = Env::window(win.id);
        let callbacks = self.config.on_window_detected.clone().into_iter();
        let matching = callbacks.filter(|x| self.callback_matches(&x.matcher, window, &env));
        let matching: Vec<Value> = matching.map(|x| x.run.describe(&|x| x.describe()).into()).collect();
        info.insert("Nospace.on-window-detected".into(), matching.into());
        let json = pretty_json(&Value::Object(info.into_iter().collect()));
        prefix_lines(&json, &format!("{}.{} ||| ", win.app.id, win.id))
    }
}

/// None: there is no config, use the built-in one
pub fn find_config() -> Res<Option<PathBuf>> {
    let home = PathBuf::from(std::env::var_os("USERPROFILE").ok_or("USERPROFILE isn't set")?);
    let xdg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or(home.join(".config"));
    let candidates = [home.join(".nospace.toml"), xdg.join("nospace").join("nospace.toml")];
    let mut existing: Vec<_> = candidates.into_iter().filter(|x| x.is_file()).collect();
    if existing.len() > 1 {
        let list: Vec<_> = existing.iter().map(|x| x.display().to_string()).collect();
        return Err(format!("Ambiguous config error. Several configs found:\n{}", list.join("\n")));
    }
    Ok(existing.pop())
}
