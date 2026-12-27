//! Runs commands. Port of command/impl

use crate::args::*;
use crate::config::MAIN_MODE;
use crate::focus::Focus;
use crate::format::*;
use crate::session::{DebugWindows, DEBUG_WINDOWS_LIMIT};
use crate::shell::Shell;
use crate::tree::*;
use crate::util::*;
use crate::wm::Wm;
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The window or the workspace that commands apply to by default. None: the focused one
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Env {
    pub window_id: Option<WindowId>,
    pub workspace: Option<String>,
}

impl Env {
    pub fn window(id: WindowId) -> Env {
        Env { window_id: Some(id), workspace: None }
    }

    pub fn with_focus(&self, wm: &Wm, focus: &Focus) -> Env {
        match focus.window {
            Some(window) => Env::window(wm.tree.win(window).id),
            None => Env { window_id: None, workspace: Some(focus.workspace.clone()) },
        }
    }

    /// Environment variables for external programs
    pub fn exec_env(&self, base: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut env = base.clone();
        if let Some(id) = self.window_id {
            env.insert("AEROSPACE_WINDOW_ID".into(), id.to_string());
        }
        if let Some(name) = &self.workspace {
            env.insert("AEROSPACE_WORKSPACE".into(), name.clone());
        }
        env
    }
}

#[derive(Clone, Debug, Default)]
pub struct Io {
    stdin: String,
    pub stdout: Vec<String>,
    pub stderr: Vec<String>,
}

impl Io {
    pub fn new(stdin: &str) -> Io {
        Io { stdin: stdin.into(), ..Default::default() }
    }
    fn out(&mut self, s: impl Into<String>) -> i32 {
        self.stdout.push(s.into());
        OK
    }
    /// Prints a warning
    fn note(&mut self, s: impl Into<String>) -> i32 {
        self.stderr.push(s.into());
        OK
    }
    fn fail(&mut self, s: impl Into<String>) -> i32 {
        self.stderr.push(s.into());
        FAIL
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Output {
    pub exit_code: i32,
    pub stdout: Vec<String>,
    pub stderr: Vec<String>,
}

const OK: i32 = 0;
/// `test` and `false`
const FALSE: i32 = 1;
const FAIL: i32 = 2;
const NO_WINDOW: &str = "No window is focused";
const TIP: &str = "Tip: use --fail-if-noop to exit with non-zero code";
const DISCLAIMER: &str = "!!! DISCLAIMER !!!
!!! 'debug-windows' command is not stable API. Please don't rely on the command existence and output format !!!
!!! The only intended use case is to report bugs about incorrect windows handling !!!";

fn code(ok: bool) -> i32 {
    if ok { OK } else { FAIL }
}

fn noop(io: &mut Io, fail: bool, message: impl AsRef<str>) -> i32 {
    if fail { FAIL } else { io.note(format!("{}. {TIP}", message.as_ref())) }
}

fn toggled(toggle: Toggle, current: bool) -> bool {
    match toggle {
        Toggle::On => true,
        Toggle::Off => false,
        Toggle::Toggle => !current,
    }
}

/// The element at the index, which may be out of bounds
fn at<T: Clone>(list: &[T], index: isize, wrap: bool) -> Option<T> {
    if list.is_empty() {
        return None;
    }
    let index = if wrap { index.rem_euclid(list.len() as isize) } else { index };
    usize::try_from(index).ok().and_then(|x| list.get(x)).cloned()
}

fn step(next: NextPrev) -> isize {
    if next == NextPrev::Next { 1 } else { -1 }
}

impl Wm {
    pub fn run_script(&mut self, script: &Script, env: &Env, stdin: &str) -> Output {
        let mut io = Io::new(stdin);
        let exit_code = self.run_shell(script, env, &mut io);
        Output { exit_code, stdout: io.stdout, stderr: io.stderr }
    }

    pub fn run_shell(&mut self, script: &Script, env: &Env, io: &mut Io) -> i32 {
        match script {
            Shell::Empty => OK,
            Shell::Cmd(command) => {
                let result = self.run_command(command, env, io);
                if command.resets_closed_windows_cache() {
                    self.closed_windows = Default::default();
                }
                self.refresh_model();
                result
            }
            Shell::Seq(list) => list.iter().fold(OK, |_, x| self.run_shell(x, env, io)),
            Shell::And(list) => {
                let mut result = OK;
                for x in list {
                    result = self.run_shell(x, env, io);
                    if result != OK {
                        break;
                    }
                }
                result
            }
            Shell::Or(list) => {
                let mut result = FAIL;
                for x in list {
                    result = self.run_shell(x, env, io);
                    if result == OK {
                        break;
                    }
                }
                result
            }
            // Like 'set -o pipefail'
            Shell::Pipe(list) => {
                let mut result = OK;
                let mut stdin = std::mem::take(&mut io.stdin);
                let mut stdout = vec![];
                for x in list {
                    let mut part = Io::new(&stdin);
                    let exit_code = self.run_shell(x, env, &mut part);
                    if exit_code != OK {
                        result = exit_code;
                    }
                    io.stderr.append(&mut part.stderr);
                    stdin = part.stdout.join("\n");
                    stdout = part.stdout;
                }
                io.stdout.append(&mut stdout);
                result
            }
        }
    }

    fn target(&mut self, command: &Command, env: &Env, io: &mut Io) -> Option<Focus> {
        let window = |wm: &Wm, id: WindowId, io: &mut Io, source: &str| {
            let Some(window) = wm.window_node(id) else {
                io.fail(format!("Invalid <window-id> {id} {source}"));
                return None;
            };
            let result = wm.window_focus(window);
            if result.is_none() {
                io.fail(format!("Window {id} doesn't belong to any monitor. And thus can't even define a focused workspace"));
            }
            result
        };
        if let Some(id) = command.window_id {
            window(self, id, io, "passed to --window-id")
        } else if let Some(name) = &command.workspace {
            self.workspace(name);
            Some(self.workspace_focus(name))
        } else if let Some(id) = env.window_id {
            window(self, id, io, "specified in AEROSPACE_WINDOW_ID env variable")
        } else if let Some(name) = &env.workspace {
            self.workspace(name);
            Some(self.workspace_focus(name))
        } else {
            Some(self.focus())
        }
    }

    pub fn run_command(&mut self, command: &Command, env: &Env, io: &mut Io) -> i32 {
        // Commands without a target
        match &command.cmd {
            Cmd::True => return OK,
            Cmd::False => return FALSE,
            Cmd::Config { mode, json, keys } => return self.config_command(mode, *json, *keys, io),
            Cmd::DebugWindows => return self.debug_windows(command, env, io),
            Cmd::Enable { state, fail_if_noop } => return self.enable(*state, *fail_if_noop, io),
            Cmd::Eval { expr } => {
                return match parse_script(expr, false, false) {
                    Ok(script) => self.run_shell(&script, env, io),
                    Err(ParseError::Help(_)) => io.fail("--help is not supported inside eval command"),
                    Err(ParseError::Failure(message)) => io.fail(message),
                }
            }
            Cmd::ExecAndForget { script, new_window_app } => {
                let vars = env.exec_env(&self.config.exec_env);
                self.platform.exec(script, &vars);
                if let Some(app) = new_window_app {
                    self.begin_window_launch(app);
                }
                return OK;
            }
            Cmd::FocusBackAndForth => {
                return match self.prev_focus() {
                    Some(it) => code(self.set_focus(it)),
                    None => io.fail("Prev window has been closed"),
                }
            }
            Cmd::Layout { toggle_between, for_next_detected: true, .. } => {
                self.next_window_layout = toggle_between.first().copied();
                return OK;
            }
            Cmd::ListApps { hidden, output } => return self.list_apps(*hidden, output, io),
            Cmd::ListExecEnvVars => {
                io.stdout.extend(self.config.exec_env.iter().map(|x| format!("{}={}", x.0, x.1)));
                return OK;
            }
            Cmd::ListModes { current, count, json } => return self.list_modes(*current, *count, *json, io),
            Cmd::ListMonitors { focused, mouse, output } => return self.list_monitors(*focused, *mouse, output, io),
            Cmd::ListWindows { filter, output } => return self.list_windows(filter, output, io),
            Cmd::ListWorkspaces { monitors, visible, empty, output } => {
                return self.list_workspaces(monitors, *visible, *empty, output, io)
            }
            Cmd::Mode(mode) => {
                self.activate_mode(Some(mode));
                return OK;
            }
            Cmd::ReloadConfig { no_gui, dry_run, warnings_as_errors } => {
                let result = self.reload_config(*no_gui, *dry_run, *warnings_as_errors);
                io.stdout.extend(result.stdout);
                io.stderr.extend(result.stderr);
                return result.exit_code;
            }
            Cmd::Subscribe { .. } => return io.fail("'subscribe' is supported only in the CLI"),
            Cmd::SummonWorkspace { target, fail_if_noop } => return self.summon_workspace(target, *fail_if_noop, io),
            Cmd::TriggerBinding { mode, binding } => return self.trigger_binding_command(mode, binding, env, io),
            Cmd::Volume { action, gui } => {
                return match self.platform.set_volume(*action, *gui) {
                    Ok(()) => OK,
                    Err(message) => io.fail(message),
                }
            }
            Cmd::WorkspaceBackAndForth => return self.workspace_back_and_forth(),
            _ => {}
        }

        let Some(target) = self.target(command, env, io) else { return FAIL };
        let stdin = if command.stdin == Some(true) { Some(std::mem::take(&mut io.stdin)) } else { None };
        // Commands that work without a window
        match &command.cmd {
            Cmd::BalanceSizes => {
                let root = self.root(&target.workspace);
                self.balance(root);
                return OK;
            }
            Cmd::Echo { args, stderr } => return self.echo(args, *stderr, &target, io),
            Cmd::Flatten => {
                let root = self.root(&target.workspace);
                for window in self.tree.leaves(root) {
                    self.tree.bind(window, root, 1.0, LAST);
                }
                return OK;
            }
            Cmd::Focus { .. } => return self.focus_command(&command.cmd, &target, io),
            Cmd::FocusMonitor { target: monitor, wrap } => {
                let current = self.workspace_monitor(&target.workspace).uuid.clone();
                return match self.resolve_target_monitor(monitor, &current, *wrap) {
                    Ok(monitor) => {
                        let name = self.active_workspace(&monitor);
                        code(self.focus_workspace(&name))
                    }
                    Err(message) => io.fail(message),
                };
            }
            Cmd::Layout { toggle_between, root, fail_if_noop, .. } => {
                return self.layout_command(toggle_between, *root, *fail_if_noop, &target, io)
            }
            Cmd::MoveMouse { target: mouse, fail_if_noop } => return self.move_mouse(*mouse, *fail_if_noop, &target, io),
            Cmd::MoveWindowsToWorkspace { target: name, focus_follows, fail_if_noop } => {
                return self.move_windows_to_workspace(&target, name, *focus_follows, *fail_if_noop, io)
            }
            Cmd::MoveWorkspaceToMonitor { target: monitor, wrap } => {
                let current = self.workspace_monitor(&target.workspace).uuid.clone();
                return match self.resolve_target_monitor(monitor, &current, *wrap) {
                    Ok(monitor) if monitor == current || self.move_workspace(&target.workspace, &monitor) => OK,
                    Ok(monitor) => io.fail(self.force_assigned_message(&target.workspace, &monitor)),
                    Err(message) => io.fail(message),
                };
            }
            Cmd::Resize { dimension, units } => return self.resize(*dimension, *units, &target, io),
            Cmd::RunCallback { callback, every_window } => {
                return self.run_callback(*callback, *every_window, env, &target, io)
            }
            Cmd::Split(_) if self.config.flatten_containers => {
                return io.fail(
                    "'split' has no effect when 'enable-normalization-flatten-containers' normalization enabled. \
                    My recommendation: keep the normalizations enabled, and prefer 'join-with' over 'split'.",
                )
            }
            Cmd::Test { not, lhs, regex, rhs } => {
                return match self.test(lhs, *regex, rhs, &target) {
                    Ok(it) => if it != *not { OK } else { FALSE },
                    Err(message) => io.fail(message),
                }
            }
            Cmd::Workspace { .. } => return self.workspace_command(&command.cmd, &target, stdin, io),
            _ => {}
        }

        let Some(window) = target.window else {
            let is_close = matches!(command.cmd, Cmd::Close { .. } | Cmd::CloseAllButCurrent { .. });
            return io.fail(if is_close { "Empty workspace" } else { NO_WINDOW });
        };
        match &command.cmd {
            Cmd::Close { quit_if_last } => self.close(window, *quit_if_last),
            Cmd::CloseAllButCurrent { quit_if_last } => {
                for other in self.windows_of(&target.workspace) {
                    // Quitting an app closes all its windows
                    if other != window && self.tree.contains(other) {
                        self.close(other, *quit_if_last);
                    }
                }
                OK
            }
            Cmd::Fullscreen { toggle, no_outer_gaps, fail_if_noop } => {
                let win = self.tree.win_mut(window);
                let new = toggled(*toggle, win.fullscreen);
                if new == win.fullscreen {
                    return noop(io, *fail_if_noop, if new { "Already fullscreen" } else { "Already not fullscreen" });
                }
                win.fullscreen = new;
                win.no_outer_gaps = *no_outer_gaps;
                // Focus on its own workspace
                self.tree.mark_mru(window);
                OK
            }
            Cmd::JoinWith(direction) => self.join_with(window, *direction, io),
            Cmd::NativeFullscreen { toggle, fail_if_noop } => {
                let id = self.tree.win(window).id;
                let current = self.tree.parent_kind(window) == Some(ContainerKind::Fullscreen);
                let new = toggled(*toggle, current);
                if new == current {
                    return noop(io, *fail_if_noop, if new { "Already fullscreen" } else { "Already not fullscreen" });
                }
                self.ignored_maximize.remove(&id);
                self.platform.set_maximized(id, new);
                if new {
                    let parent = self.tree.parent_kind(window);
                    self.tree.win_mut(window).prev_parent = parent;
                    let container = self.fullscreen(&target.workspace);
                    self.tree.bind(window, container, 1.0, LAST);
                } else {
                    self.leave_native_state(window, &target.workspace);
                }
                OK
            }
            Cmd::NativeMinimize => {
                let parent = self.tree.parent_kind(window);
                self.tree.win_mut(window).prev_parent = parent;
                self.platform.minimize(self.tree.win(window).id);
                self.tree.bind(window, self.minimized, 1.0, LAST);
                OK
            }
            Cmd::Move { .. } => self.move_command(&command.cmd, window, &target, io),
            Cmd::MoveNodeToMonitor { target: monitor, wrap, focus_follows, fail_if_noop } => {
                self.move_node_to_monitor(window, monitor, *wrap, *focus_follows, *fail_if_noop, io)
            }
            Cmd::MoveNodeToWorkspace { target: to, wrap, focus_follows, fail_if_noop } => {
                let name = match to {
                    WorkspaceTarget::Direct(name) => name.clone(),
                    WorkspaceTarget::Relative(next) => {
                        match self.next_prev_workspace(&target.workspace, *next, *wrap, stdin) {
                            Ok(it) => it,
                            Err(message) => return io.fail(message),
                        }
                    }
                };
                self.move_to_workspace(window, &name, *focus_follows, *fail_if_noop, LAST, io)
            }
            Cmd::Split(arg) => self.split(window, *arg, io),
            Cmd::Swap { target: to, swap_focus, wrap } => self.swap(window, *to, *swap_focus, *wrap, &target.workspace),
            other => unreachable!("{other:?}"),
        }
    }

    // ---- Windows

    fn close(&mut self, window: NodeId, quit_if_last: bool) -> i32 {
        let win = self.tree.win(window).clone();
        if quit_if_last {
            let same_app = |x: &NodeId| self.tree.win(*x).app.pid == win.app.pid;
            if self.tree.all_windows().iter().filter(|x| same_app(x)).count() == 1 {
                self.platform.quit_app(win.app.pid);
                return OK;
            }
        }
        self.platform.close(win.id);
        OK
    }

    fn balance(&mut self, id: NodeId) {
        let Some((_, layout)) = self.tree.tiling(id) else { return };
        for child in self.tree.children(id).to_vec() {
            if layout == Layout::Tiles {
                self.tree.node_mut(child).weight = 1.0;
            }
            self.balance(child);
        }
    }

    fn focus_command(&mut self, cmd: &Cmd, target: &Focus, io: &mut Io) -> i32 {
        let Cmd::Focus { fail_if_fullscreen, fail_if_native_fullscreen, floating_as_tiling, .. } = cmd else {
            unreachable!()
        };
        if target.window.is_some_and(|x| self.is_blocked(x, *fail_if_fullscreen, *fail_if_native_fullscreen)) {
            return FAIL;
        }
        let floating = if *floating_as_tiling { self.pretend_floating_are_tiling(&target.workspace) } else { vec![] };
        let result = self.focus_target(cmd, target, io);
        if !floating.is_empty() {
            let node = self.workspace(&target.workspace);
            let mru = self.tree.mru_window(node);
            for (window, weight) in floating {
                let container = self.floating(&target.workspace);
                self.tree.bind(window, container, weight, LAST);
            }
            if let Some(mru) = mru {
                self.tree.mark_mru(mru);
            }
        }
        result
    }

    fn is_blocked(&self, window: NodeId, if_fullscreen: bool, if_native: bool) -> bool {
        if_fullscreen && self.tree.win(window).fullscreen
            || if_native && self.tree.parent_kind(window) == Some(ContainerKind::Fullscreen)
    }

    fn focus_target(&mut self, cmd: &Cmd, target: &Focus, io: &mut Io) -> i32 {
        let Cmd::Focus { target: to, all_monitors, edge, .. } = cmd else { unreachable!() };
        match *to {
            FocusTarget::Dir(direction) => {
                let found = target.window.and_then(|x| self.tree.closest_parent(x, direction, None));
                if let Some((parent, index)) = found {
                    let sibling = self.tree.children(parent)[index.wrapping_add_signed(direction.focus_offset())];
                    let window = self.tree.leaf_snapped_to(sibling, direction.opposite());
                    return code(window.is_some_and(|x| self.focus_window(x)));
                }
                if !all_monitors {
                    return match edge {
                        FocusEdge::Stop => OK,
                        FocusEdge::WrapWorkspace => self.wrap_focus(target, direction, io),
                        FocusEdge::Fail | FocusEdge::WrapAllMonitors => FAIL,
                    };
                }
                let current = self.workspace_monitor(&target.workspace).uuid.clone();
                let (monitors, index) = self.monitors_in_direction(&current, direction);
                if let Some(monitor) = at(&monitors, index, false) {
                    let name = self.active_workspace(&monitor);
                    return code(self.focus_workspace(&name));
                }
                match edge {
                    FocusEdge::Stop => OK,
                    FocusEdge::Fail => FAIL,
                    FocusEdge::WrapWorkspace => self.wrap_focus(target, direction, io),
                    FocusEdge::WrapAllMonitors => {
                        let name = self.active_workspace(&at(&monitors, index, true).unwrap());
                        let root = self.root(&name);
                        if let Some(window) = self.tree.leaf_snapped_to(root, direction.opposite()) {
                            self.tree.mark_mru(window);
                        }
                        code(self.focus_workspace(&name))
                    }
                }
            }
            FocusTarget::WindowId(id) => match self.window_node(id) {
                Some(window) => {
                    // A minimized window can be focused only after it's restored
                    if self.tree.parent_kind(window) == Some(ContainerKind::Minimized) {
                        self.platform.unminimize(id);
                        let workspace = self.focused.workspace.clone();
                        self.leave_native_state(window, &workspace);
                    }
                    code(self.focus_window(window))
                }
                None => io.fail(format!("Can't find window with ID {id}")),
            },
            FocusTarget::DfsIndex(index) => {
                let root = self.root(&target.workspace);
                match self.tree.leaves(root).get(index as usize) {
                    Some(window) => code(self.focus_window(*window)),
                    None => io.fail(format!("Can't find window with DFS index {index}")),
                }
            }
            FocusTarget::Dfs(next) => {
                let root = self.root(&target.workspace);
                let windows = self.tree.leaves(root);
                let Some(current) = windows.iter().position(|x| Some(*x) == target.window) else { return FAIL };
                match at(&windows, current as isize + step(next), *edge == FocusEdge::WrapWorkspace) {
                    Some(window) => code(self.focus_window(window)),
                    None => code(*edge == FocusEdge::Stop),
                }
            }
        }
    }

    fn wrap_focus(&mut self, target: &Focus, direction: Direction, io: &mut Io) -> i32 {
        let root = self.root(&target.workspace);
        match self.tree.leaf_snapped_to(root, direction.opposite()) {
            Some(window) => code(self.focus_window(window)),
            None => io.fail(NO_WINDOW),
        }
    }

    /// Temporarily inserts floating windows into the tiling layout according to their position.
    /// Returns the windows with their original weights
    fn pretend_floating_are_tiling(&mut self, workspace: &str) -> Vec<(NodeId, f64)> {
        let node = self.workspace(workspace);
        let mru = self.tree.mru_window(node);
        let root = self.root(workspace);
        let area = self.padded_rect(self.workspace_monitor(workspace));
        let mut places = vec![];
        for window in self.floating_windows(workspace) {
            let Some(center) = self.platform.rect(self.tree.win(window).id).map(|x| x.center()) else { continue };
            let place = self.tiling_window_at_virtual(area.clamp(center), root).and_then(|x| {
                let parent = self.tree.tiling_parent(x)?;
                let (orientation, layout) = self.tree.tiling(parent)?;
                let target = self.tree.node(x).virt?.center();
                let is_after = center.projection(orientation) >= target.projection(orientation);
                let index = match layout {
                    Layout::Tiles => self.tree.index(x) + is_after as usize,
                    Layout::Accordion if is_after => self.tree.children(parent).len(),
                    Layout::Accordion => 0,
                };
                Some((parent, index))
            });
            let (parent, index) = place.unwrap_or((root, 0));
            let position = center.projection(self.tree.tiling(parent).unwrap().0);
            places.push((window, self.tree.node(window).weight, parent, index, position));
        }
        // From the last to the first, so that the indices stay correct
        places.sort_by(|a, b| b.4.total_cmp(&a.4));
        for (window, _, parent, index, _) in &places {
            self.tree.bind(*window, *parent, 1.0, *index);
        }
        if let Some(mru) = mru {
            self.tree.mark_mru(mru);
        }
        places.into_iter().map(|x| (x.0, x.1)).collect()
    }

    fn tiling_window_at_virtual(&self, p: Point, id: NodeId) -> Option<NodeId> {
        let Some((_, layout)) = self.tree.tiling(id) else { return Some(id) };
        let child = match layout {
            Layout::Tiles => {
                let contains = |x: &NodeId| self.tree.node(*x).virt.is_some_and(|x| x.contains(p));
                self.tree.children(id).iter().copied().find(contains)?
            }
            Layout::Accordion => self.tree.mru_child(id)?,
        };
        self.tiling_window_at_virtual(p, child)
    }

    fn join_with(&mut self, window: NodeId, direction: Direction, io: &mut Io) -> i32 {
        let Some((parent, index)) = self.tree.closest_parent(window, direction, None) else {
            return io.fail("No windows in the specified direction");
        };
        let other = self.tree.children(parent)[index.wrapping_add_signed(direction.focus_offset())];
        let orientation = self.tree.tiling(parent).unwrap().0.opposite();
        let place = self.tree.unbind(other).unwrap();
        let container = self.tree.create_tiling(orientation, Layout::Tiles, parent, place.weight, place.index);
        self.tree.unbind(window);
        self.tree.bind(other, container, WEIGHT_AUTO, 0);
        self.tree.bind(window, container, WEIGHT_AUTO, if direction.is_positive() { 0 } else { LAST });
        OK
    }

    fn layout_command(&mut self, toggle: &[LayoutDescription], root: bool, fail: bool, target: &Focus, io: &mut Io) -> i32 {
        let window = target.window.filter(|_| !root);
        // None: floating
        let container = match window.map(|x| (self.tree.parent_kind(x), self.tree.parent(x))) {
            None => Some(self.root(&target.workspace)),
            Some((Some(ContainerKind::Tiling), parent)) => parent,
            Some((Some(ContainerKind::Floating), _)) => None,
            Some(_) => {
                return io.fail(
                    "Can't change layout for macOS minimized, fullscreen windows or windows or hidden apps. \
                    This behavior is subject to change",
                )
            }
        };
        let current = container.map(|x| self.tree.tiling(x).unwrap());
        // The orientation and the layout that the description asks for
        let wanted = |x: LayoutDescription| match x {
            LayoutDescription::Accordion => (None, Some(Layout::Accordion)),
            LayoutDescription::Tiles => (None, Some(Layout::Tiles)),
            LayoutDescription::Horizontal => (Some(Orientation::H), None),
            LayoutDescription::Vertical => (Some(Orientation::V), None),
            LayoutDescription::HAccordion => (Some(Orientation::H), Some(Layout::Accordion)),
            LayoutDescription::VAccordion => (Some(Orientation::V), Some(Layout::Accordion)),
            LayoutDescription::HTiles => (Some(Orientation::H), Some(Layout::Tiles)),
            LayoutDescription::VTiles => (Some(Orientation::V), Some(Layout::Tiles)),
            LayoutDescription::Tiling | LayoutDescription::Floating => (None, None),
        };
        let matches = |x: LayoutDescription| match (x, current) {
            (LayoutDescription::Floating, _) => current.is_none(),
            (_, None) => false,
            (_, Some(current)) => {
                let (orientation, layout) = wanted(x);
                orientation.is_none_or(|x| x == current.0) && layout.is_none_or(|x| x == current.1)
            }
        };
        let description = toggle.iter().copied().find(|x| !matches(*x)).unwrap_or(toggle[0]);
        if matches(description) {
            return noop(io, fail, format!("Already in the requested {} mode", description.name()));
        }
        match description {
            LayoutDescription::Tiling => {
                let Some(window) = target.window else { return io.fail(NO_WINDOW) };
                self.remember_floating_size(window);
                self.relayout_window(window, &target.workspace, true);
                OK
            }
            LayoutDescription::Floating => {
                let Some(window) = target.window else { return io.fail(NO_WINDOW) };
                let (win, rect) = (self.tree.win(window).clone(), self.platform.rect(self.tree.win(window).id));
                self.bind_as_floating(window, &target.workspace);
                if let (Some((w, h)), Some(rect)) = (win.last_floating_size, rect) {
                    self.platform.set_rect(win.id, Rect::new(rect.x, rect.y, w, h));
                }
                OK
            }
            _ => match (container, current) {
                (Some(container), Some(current)) => {
                    let (orientation, layout) = wanted(description);
                    self.tree.set_layout(container, layout.unwrap_or(current.1));
                    let orientation = orientation.unwrap_or(current.0);
                    self.tree.change_orientation(container, orientation, self.config.opposite_orientation);
                    OK
                }
                _ => io.fail("The window is non-tiling"),
            },
        }
    }

    fn remember_floating_size(&mut self, window: NodeId) {
        if let Some(rect) = self.platform.rect(self.tree.win(window).id) {
            self.tree.win_mut(window).last_floating_size = Some((rect.w, rect.h));
        }
    }

    fn move_command(&mut self, cmd: &Cmd, window: NodeId, target: &Focus, io: &mut Io) -> i32 {
        let Cmd::Move { direction, all_monitors, edge, fail_if_fullscreen, fail_if_native_fullscreen } = cmd else {
            unreachable!()
        };
        let direction = *direction;
        if self.is_blocked(window, *fail_if_fullscreen, *fail_if_native_fullscreen) {
            return FAIL;
        }
        let parent = match self.tree.parent_kind(window) {
            Some(ContainerKind::Tiling) => self.tree.parent(window).unwrap(),
            Some(ContainerKind::Floating) => return io.fail("moving floating windows isn't yet supported"),
            _ => {
                return io.fail(
                    "moving macOS fullscreen, minimized windows and windows of hidden apps isn't yet supported. \
                    This behavior is subject to change",
                )
            }
        };
        let is_along = |wm: &Wm, x: NodeId| wm.tree.tiling(x).unwrap().0 == direction.orientation();
        if is_along(self, parent) {
            let sibling = self.tree.index(window).wrapping_add_signed(direction.focus_offset());
            if let Some(&other) = self.tree.children(parent).get(sibling) {
                if self.tree.is_window(other) {
                    let place = self.tree.unbind(window).unwrap();
                    self.tree.bind(window, parent, place.weight, sibling);
                } else {
                    self.move_into(window, other, direction.orientation());
                }
                return OK;
            }
        }
        // Move out: next to the closest ancestor in a container of the right orientation
        let mut node = parent;
        while let Some(outer) = self.tree.tiling_parent(node) {
            if is_along(self, outer) {
                let index = self.tree.index(node) + direction.insertion_offset();
                self.tree.bind(window, outer, WEIGHT_AUTO, index);
                return OK;
            }
            node = outer;
        }
        if *all_monitors {
            let current = self.workspace_monitor(&target.workspace).uuid.clone();
            let (monitors, index) = self.monitors_in_direction(&current, direction);
            if at(&monitors, index, false).is_some() {
                let follows = self.focus().window == Some(window);
                return self.move_node_to_monitor(window, &MonitorTarget::Dir(direction), false, follows, false, io);
            }
        }
        match edge {
            MoveEdge::Stop => OK,
            MoveEdge::Fail => FAIL,
            MoveEdge::CreateImplicitContainer => {
                let name = &target.workspace;
                let node = self.workspace(name);
                let prev_root = self.root(name);
                self.tree.unbind(prev_root);
                let root = self.tree.create_tiling(direction.orientation(), Layout::Tiles, node, WEIGHT_AUTO, 0);
                self.tree.bind(prev_root, root, WEIGHT_AUTO, 0);
                self.tree.bind(window, root, WEIGHT_AUTO, direction.insertion_offset());
                OK
            }
        }
    }

    fn move_into(&mut self, window: NodeId, container: NodeId, orientation: Orientation) {
        let mut target = container;
        loop {
            match self.tree.tiling(target) {
                Some((x, _)) if x == orientation => {
                    self.tree.bind(window, target, WEIGHT_AUTO, 0);
                    return;
                }
                Some(_) => target = self.tree.mru_child(target).expect("empty containers are removed by the normalization"),
                None => {
                    let parent = self.tree.parent(target).unwrap();
                    self.tree.bind(window, parent, WEIGHT_AUTO, self.tree.index(target) + 1);
                    return;
                }
            }
        }
    }

    fn move_node_to_monitor(
        &mut self,
        window: NodeId,
        target: &MonitorTarget,
        wrap: bool,
        focus_follows: bool,
        fail_if_noop: bool,
        io: &mut Io,
    ) -> i32 {
        let workspace = self.workspace_of(window).unwrap();
        let current = self.workspace_monitor(&workspace).uuid.clone();
        let monitor = match self.resolve_target_monitor(target, &current, wrap) {
            Ok(it) => it,
            Err(message) => return io.fail(message),
        };
        let name = self.active_workspace(&monitor);
        let root = self.root(&name);
        let orientation = self.tree.tiling(root).unwrap().0;
        let to_start = matches!(target, MonitorTarget::Dir(x) if x.is_positive() && x.orientation() == orientation);
        self.move_to_workspace(window, &name, focus_follows, fail_if_noop, if to_start { 0 } else { LAST }, io)
    }

    fn move_to_workspace(
        &mut self,
        window: NodeId,
        name: &str,
        focus_follows: bool,
        fail_if_noop: bool,
        index: usize,
        io: &mut Io,
    ) -> i32 {
        if self.workspace_of(window).as_deref() == Some(name) {
            let id = self.tree.win(window).id;
            return noop(io, fail_if_noop, format!("Window '{id}' already belongs to workspace '{name}'"));
        }
        let container = match self.tree.parent_kind(window) {
            Some(ContainerKind::Floating) => self.floating(name),
            // It would be moved back to its container and restored from it anyway
            Some(ContainerKind::Fullscreen) => self.fullscreen(name),
            _ => self.root(name),
        };
        self.tree.bind(window, container, WEIGHT_AUTO, index);
        code(!focus_follows || self.focus_window(window))
    }

    /// The tiling layout is kept. On an empty workspace, it's moved as it is. Otherwise, the windows are added after the
    /// windows of the workspace: one by one if both layouts are the same, or else together, as one container
    fn move_windows_to_workspace(&mut self, from: &Focus, to: &str, focus_follows: bool, fail: bool, io: &mut Io) -> i32 {
        let source = from.workspace.as_str();
        if source == to {
            return noop(io, fail, format!("The windows already belong to workspace '{to}'"));
        }
        if self.is_empty(source) {
            return noop(io, fail, format!("Workspace '{source}' has no windows"));
        }
        let (source_root, root) = (self.root(source), self.root(to));
        let children = self.tree.children(source_root).to_vec();
        if children.is_empty() {
            // Only floating and fullscreen windows
        } else if self.tree.children(root).is_empty() {
            self.tree.delete(root);
            let node = self.workspace(to);
            self.tree.bind(source_root, node, WEIGHT_AUTO, LAST);
            // The layout is arranged for the monitor of the source workspace
            let orientation = self.workspaces[source].layout_monitor_orientation;
            self.workspaces.get_mut(to).unwrap().layout_monitor_orientation = orientation;
        } else if children.len() == 1 || self.tree.tiling(source_root) == self.tree.tiling(root) {
            for child in children {
                self.tree.bind(child, root, WEIGHT_AUTO, LAST);
            }
        } else {
            self.tree.bind(source_root, root, WEIGHT_AUTO, LAST);
        }
        for window in self.windows_of(source) {
            let container = match self.tree.parent_kind(window) {
                Some(ContainerKind::Fullscreen) => self.fullscreen(to),
                _ => self.floating(to),
            };
            self.tree.bind(window, container, WEIGHT_AUTO, LAST);
        }
        // The window that was focused on the source workspace becomes focused on the target workspace
        if let Some(window) = from.window {
            self.tree.mark_mru(window);
        }
        code(!focus_follows || self.focus_workspace(to))
    }

    fn resize(&mut self, dimension: Dimension, units: Units, target: &Focus, io: &mut Io) -> i32 {
        let ancestors = target.window.map(|x| self.tree.with_parents(x)).unwrap_or_default();
        // Nodes in tiles containers, with the container and its orientation
        let candidates: Vec<_> = ancestors
            .into_iter()
            .filter_map(|x| {
                let parent = self.tree.tiling_parent(x)?;
                let (orientation, layout) = self.tree.tiling(parent)?;
                (layout == Layout::Tiles).then_some((x, parent, orientation))
            })
            .collect();
        let orientation = match dimension {
            Dimension::Width => Some(Orientation::H),
            Dimension::Height => Some(Orientation::V),
            Dimension::Smart => candidates.first().map(|x| x.2),
            Dimension::SmartOpposite => candidates.first().map(|x| x.2.opposite()),
        };
        let Some(&(node, parent, _)) = candidates.iter().find(|x| Some(x.2) == orientation) else {
            return io.fail(
                "resize command doesn't support floating windows yet https://github.com/nikitabobko/AeroSpace/issues/9",
            );
        };
        let scale = self.workspace_monitor(&target.workspace).scale;
        let weight = self.tree.node(node).weight;
        let diff = match units {
            Units::Set(x) => x as f64 * scale - weight,
            Units::Add(x) => x as f64 * scale,
            Units::Subtract(x) => -(x as f64) * scale,
        };
        let siblings: Vec<_> = self.tree.children(parent).iter().copied().filter(|x| *x != node).collect();
        if siblings.is_empty() {
            return FAIL;
        }
        for sibling in &siblings {
            self.tree.node_mut(*sibling).weight -= diff / siblings.len() as f64;
        }
        self.tree.node_mut(node).weight += diff;
        OK
    }

    fn split(&mut self, window: NodeId, arg: SplitArg, io: &mut Io) -> i32 {
        let parent = match self.tree.parent_kind(window) {
            Some(ContainerKind::Tiling) => self.tree.parent(window).unwrap(),
            Some(ContainerKind::Floating) => return io.fail("Can't split floating windows"),
            _ => {
                return io.fail(
                    "Can't split macos fullscreen, minimized windows and windows of hidden apps. \
                    This behavior may change in the future",
                )
            }
        };
        let orientation = match arg {
            SplitArg::Vertical => Orientation::V,
            SplitArg::Horizontal => Orientation::H,
            SplitArg::Opposite => self.tree.tiling(parent).unwrap().0.opposite(),
        };
        if self.tree.children(parent).len() == 1 {
            self.tree.change_orientation(parent, orientation, self.config.opposite_orientation);
        } else {
            let place = self.tree.unbind(window).unwrap();
            let container = self.tree.create_tiling(orientation, Layout::Tiles, parent, place.weight, place.index);
            self.tree.bind(window, container, WEIGHT_AUTO, 0);
        }
        OK
    }

    fn swap(&mut self, window: NodeId, target: DirOrDfs, swap_focus: bool, wrap: bool, workspace: &str) -> i32 {
        let root = self.root(workspace);
        let other = match target {
            DirOrDfs::Dir(direction) => match self.tree.closest_parent(window, direction, None) {
                Some((parent, index)) => {
                    let sibling = self.tree.children(parent)[index.wrapping_add_signed(direction.focus_offset())];
                    self.tree.leaf_snapped_to(sibling, direction.opposite())
                }
                None if wrap => self.tree.leaf_snapped_to(root, direction.opposite()),
                None => None,
            },
            DirOrDfs::Dfs(next) => {
                let windows = self.tree.leaves(root);
                let index = windows.iter().position(|x| *x == window);
                index.and_then(|x| at(&windows, x as isize + step(next), wrap))
            }
        };
        let Some(other) = other else { return FAIL };
        // The first argument becomes the most recent one
        self.tree.swap_windows(window, other);
        code(!swap_focus || self.focus_window(other))
    }

    // ---- Workspaces and monitors

    /// Monitors in the row or in the column of the current one, and the index of the next one in the direction
    fn monitors_in_direction(&self, current: &str, direction: Direction) -> (Vec<String>, isize) {
        let Some(rect) = self.monitor(current).map(|x| x.rect) else { return (vec![], 0) };
        let relation = |other: Rect| {
            let overlaps = rect.y < other.max_y() && other.y < rect.max_y();
            if overlaps { Orientation::H } else { Orientation::V }
        };
        let monitors = self.sorted_monitors().into_iter();
        let monitors = monitors.filter(|x| x.uuid == current || relation(x.rect) == direction.orientation());
        let monitors: Vec<_> = monitors.map(|x| x.uuid.clone()).collect();
        let index = monitors.iter().position(|x| x == current).unwrap() as isize + direction.focus_offset();
        (monitors, index)
    }

    fn resolve_target_monitor(&self, target: &MonitorTarget, current: &str, wrap: bool) -> Res<String> {
        match target {
            MonitorTarget::Dir(direction) => {
                let (monitors, index) = self.monitors_in_direction(current, *direction);
                at(&monitors, index, wrap).ok_or(format!("No monitors in direction {}", direction.name()))
            }
            MonitorTarget::Relative(next) => {
                let monitors: Vec<_> = self.sorted_monitors().into_iter().map(|x| x.uuid.clone()).collect();
                let index = monitors.iter().position(|x| x == current).ok_or("Can't find current monitor")?;
                at(&monitors, index as isize + step(*next), wrap).ok_or("Can't find target monitor".into())
            }
            MonitorTarget::Patterns(patterns) => {
                let monitor = patterns.iter().find_map(|x| self.resolve_monitor(x));
                monitor.map(|x| x.uuid.clone()).ok_or("None of the monitors match the pattern(s)".into())
            }
        }
    }

    fn force_assigned_message(&self, workspace: &str, monitor: &str) -> String {
        let monitor = self.monitor(monitor).map_or("", |x| &x.name);
        format!(
            "Can't move workspace '{workspace}' to monitor '{monitor}'. workspace-to-monitor-force-assignment doesn't allow it"
        )
    }

    fn summon_workspace(&mut self, name: &str, fail_if_noop: bool, io: &mut Io) -> i32 {
        self.workspace(name);
        let monitor = self.workspace_monitor(&self.focused.workspace).uuid.clone();
        if self.active_workspace(&monitor) == name {
            return noop(io, fail_if_noop, format!("Workspace '{name}' is already visible on the focused monitor"));
        }
        if self.move_workspace(name, &monitor) {
            code(self.focus_workspace(name))
        } else {
            io.fail(self.force_assigned_message(name, &monitor))
        }
    }

    fn workspace_back_and_forth(&mut self) -> i32 {
        match self.prev_workspace.as_ref().map(|x| x.0.clone()) {
            Some(name) => {
                self.focus_workspace(&name);
                OK
            }
            None => FAIL,
        }
    }

    fn workspace_command(&mut self, cmd: &Cmd, target: &Focus, stdin: Option<String>, io: &mut Io) -> i32 {
        let Cmd::Workspace { target: to, auto_back_and_forth, cycle_windows, wrap, fail_if_noop } = cmd else {
            unreachable!()
        };
        let name = match to {
            WorkspaceTarget::Relative(next) => match self.next_prev_workspace(&target.workspace, *next, *wrap, stdin) {
                Ok(it) => it,
                Err(message) => return io.fail(message),
            },
            WorkspaceTarget::Direct(name) if *name == target.workspace && *auto_back_and_forth => {
                return self.workspace_back_and_forth()
            }
            WorkspaceTarget::Direct(name) if *name == target.workspace && *cycle_windows => {
                return self.focus_next_window(target, io)
            }
            WorkspaceTarget::Direct(name) => name.clone(),
        };
        if name == target.workspace {
            return noop(io, *fail_if_noop, format!("Workspace '{name}' is already focused"));
        }
        self.workspace(&name);
        // An empty workspace is displayed on the focused monitor rather than on the monitor it belongs to.
        // Not if workspace-to-monitor-force-assignment forbids it: then the focus goes to the monitor of the workspace
        if self.is_empty(&name) {
            let monitor = self.workspace_monitor(&target.workspace).uuid.clone();
            let _ = self.move_workspace(&name, &monitor);
        }
        code(self.focus_workspace(&name))
    }

    /// Tiling windows first, then floating ones, wrapping around
    fn focus_next_window(&mut self, target: &Focus, io: &mut Io) -> i32 {
        let root = self.root(&target.workspace);
        let windows = [self.tree.leaves(root), self.floating_windows(&target.workspace)].concat();
        if windows.is_empty() {
            return io.note(format!("Workspace '{}' has no windows to cycle through", target.workspace));
        }
        let next = windows.iter().position(|x| Some(*x) == target.window).map_or(0, |x| x + 1);
        code(self.focus_window(windows[next % windows.len()]))
    }

    fn next_prev_workspace(&mut self, current: &str, next: NextPrev, wrap: bool, stdin: Option<String>) -> Res<String> {
        let workspaces = match stdin {
            Some(stdin) => stdin.split_whitespace().map(parse_workspace_name).collect::<Res<Vec<_>>>()?,
            None => {
                let monitor = self.workspace_monitor(current).uuid.clone();
                let mut names = self.workspace_names();
                names.retain(|x| x == current || self.workspace_monitor(x).uuid == monitor);
                names
            }
        };
        if workspaces.is_empty() {
            return Err("The list of workspaces is empty".into());
        }
        let index = workspaces.iter().position(|x| x == current).map_or(0, |x| x as isize + step(next));
        at(&workspaces, index, wrap).ok_or_else(|| {
            let edge = if index < 0 { "beginning" } else { "end" };
            format!("Reached the {edge} of the supplied workspaces list")
        })
    }

    fn move_mouse(&mut self, mouse: MouseTarget, fail_if_noop: bool, target: &Focus, io: &mut Io) -> i32 {
        let (rect, is_lazy, what) = match mouse {
            MouseTarget::MonitorLazy | MouseTarget::MonitorForce => {
                (self.workspace_monitor(&target.workspace).rect, mouse == MouseTarget::MonitorLazy, "monitor")
            }
            MouseTarget::WindowLazy | MouseTarget::WindowForce => {
                let Some(window) = target.window else { return io.fail(NO_WINDOW) };
                let id = self.tree.win(window).id;
                let Some(rect) = self.tree.node(window).physical.or_else(|| self.platform.rect(id)) else {
                    return io.fail(format!("Failed to get rect of window '{id}'"));
                };
                (rect, mouse == MouseTarget::WindowLazy, "window")
            }
        };
        if is_lazy && rect.contains(self.platform.cursor()) {
            return noop(io, fail_if_noop, format!("The mouse already belongs to the {what}"));
        }
        self.platform.set_cursor(rect.center());
        OK
    }

    // ---- Queries

    fn print_list(&self, objs: Vec<Obj>, output: &crate::args::Output, default: bool, io: &mut Io) -> i32 {
        if output.count {
            return io.out(objs.len().to_string());
        }
        if output.json {
            return match self.format_json(&objs, &output.format, default) {
                Ok(json) => io.out(json),
                Err(message) => io.fail(message),
            };
        }
        match self.format(&objs, &output.format) {
            Ok(lines) => {
                io.stdout.extend(lines);
                OK
            }
            Err(errors) => io.fail(join_errors(&errors.iter().map(|x| x.message()).collect::<Vec<_>>())),
        }
    }

    fn list_apps(&mut self, hidden: Option<bool>, output: &crate::args::Output, io: &mut Io) -> i32 {
        let mut apps = BTreeMap::new();
        for window in self.tree.all_windows() {
            let app = self.tree.win(window).app.clone();
            apps.insert((app.name.clone(), app.pid), app);
        }
        // Windows has no hidden apps
        let objs = if hidden == Some(true) { vec![] } else { apps.into_values().map(Obj::App).collect() };
        self.print_list(objs, output, true, io)
    }

    fn list_modes(&mut self, current: bool, count: bool, json: bool, io: &mut Io) -> i32 {
        let modes: Vec<String> = if current {
            vec![self.mode.clone().unwrap_or(MAIN_MODE.into())]
        } else {
            self.config.modes.keys().cloned().collect()
        };
        if count {
            return io.out(modes.len().to_string());
        }
        if json {
            let list: Vec<Value> = modes.iter().map(|x| json!({ "mode-id": x })).collect();
            return io.out(pretty_json(&list.into()));
        }
        io.stdout.extend(modes);
        OK
    }

    fn list_monitors(&mut self, focused: Option<bool>, mouse: Option<bool>, output: &crate::args::Output, io: &mut Io) -> i32 {
        let focused_monitor = self.workspace_monitor(&self.focused.workspace).uuid.clone();
        let mouse_monitor = self.monitor_at(self.platform.cursor()).uuid.clone();
        let mut monitors: Vec<_> = self.sorted_monitors().into_iter().map(|x| x.uuid.clone()).collect();
        monitors.retain(|x| focused.is_none_or(|it| (*x == focused_monitor) == it));
        monitors.retain(|x| mouse.is_none_or(|it| (*x == mouse_monitor) == it));
        self.print_list(monitors.into_iter().map(Obj::Monitor).collect(), output, true, io)
    }

    fn resolve_monitor_ids(&self, ids: &[MonitorId]) -> Res<Vec<String>> {
        let mut result = vec![];
        for id in ids {
            match id {
                MonitorId::Focused => result.push(self.workspace_monitor(&self.focused.workspace).uuid.clone()),
                MonitorId::Mouse => result.push(self.monitor_at(self.platform.cursor()).uuid.clone()),
                MonitorId::All => result.extend(self.monitors.iter().map(|x| x.uuid.clone())),
                MonitorId::Index(index) => {
                    let monitors = self.sorted_monitors();
                    let monitor = usize::try_from(*index).ok().and_then(|x| monitors.get(x).copied());
                    result.push(monitor.ok_or(format!("Invalid monitor ID: {}", index + 1))?.uuid.clone());
                }
            }
        }
        Ok(result)
    }

    fn list_windows(&mut self, filter: &WindowFilter, output: &crate::args::Output, io: &mut Io) -> i32 {
        let mut windows = if filter.focused {
            match self.focus().window {
                Some(window) => vec![window],
                None => return io.fail(NO_WINDOW),
            }
        } else {
            let mut names = self.workspace_names();
            if !filter.workspaces.is_empty() {
                names.retain(|name| {
                    filter.workspaces.iter().any(|x| match x {
                        WorkspaceFilter::Focused => *name == self.focused.workspace,
                        WorkspaceFilter::Visible => self.is_visible(name),
                        WorkspaceFilter::Name(x) => name == x,
                    })
                });
            }
            if !filter.monitors.is_empty() {
                match self.resolve_monitor_ids(&filter.monitors) {
                    Ok(monitors) => names.retain(|x| monitors.contains(&self.workspace_monitor(x).uuid)),
                    Err(message) => return io.fail(message),
                }
            }
            names.iter().flat_map(|x| self.windows_of(x)).collect()
        };
        windows.retain(|x| filter.pid.is_none_or(|pid| self.tree.win(*x).app.pid as i64 == pid as i64));
        let app_id = filter.app_id.as_ref();
        windows.retain(|x| app_id.is_none_or(|id| self.tree.win(*x).app.id.eq_ignore_ascii_case(id)));
        if !output.count {
            windows.sort_by_cached_key(|x| {
                let win = self.tree.win(*x);
                (win.app.name.clone(), self.platform.title(win.id))
            });
        }
        self.print_list(windows.into_iter().map(Obj::Window).collect(), output, true, io)
    }

    fn list_workspaces(
        &mut self,
        monitors: &[MonitorId],
        visible: Option<bool>,
        empty: Option<bool>,
        output: &crate::args::Output,
        io: &mut Io,
    ) -> i32 {
        let mut names = self.workspace_names();
        names.retain(|x| visible.is_none_or(|it| self.is_visible(x) == it) && empty.is_none_or(|it| self.is_empty(x) == it));
        if !monitors.is_empty() {
            match self.resolve_monitor_ids(monitors) {
                Ok(monitors) => names.retain(|x| monitors.contains(&self.workspace_monitor(x).uuid)),
                Err(message) => return io.fail(message),
            }
        }
        self.print_list(names.into_iter().map(Obj::Workspace).collect(), output, true, io)
    }

    fn expand_for(&self, target: &Focus) -> Obj {
        target.window.map_or_else(|| Obj::Workspace(target.workspace.clone()), Obj::Window)
    }

    fn echo(&mut self, args: &[Format], stderr: bool, target: &Focus, io: &mut Io) -> i32 {
        for arg in args {
            match self.format(&[self.expand_for(target)], arg) {
                Ok(lines) if stderr => io.stderr.extend(lines),
                Ok(lines) => io.stdout.extend(lines),
                Err(errors) => {
                    for e in errors {
                        io.fail(if matches!(e, ExpansionError::Unknown(_)) { NO_WINDOW } else { e.message() });
                    }
                    return FAIL;
                }
            }
        }
        OK
    }

    fn test(&mut self, lhs: Var, regex: bool, rhs: &str, target: &Focus) -> Res<bool> {
        let value = self.expand_var(lhs, &self.expand_for(target)).map_err(|e| match e {
            ExpansionError::Unknown(_) => NO_WINDOW.to_string(),
            ExpansionError::Other(message) => message,
        })?;
        let (kind, equals) = match &value {
            Value::String(s) if regex => return Ok(Regex::new(rhs)?.matches(s)),
            Value::String(s) => return Ok(s == rhs),
            Value::Bool(x) => ("Bool", rhs.parse::<bool>().map(|rhs| *x == rhs).ok()),
            it => ("Int", rhs.parse::<i64>().map(|rhs| it.as_i64() == Some(rhs)).ok()),
        };
        if regex {
            return Err(format!(
                "Interpolation variable: '{lhs}' has a type of {kind}. The {kind} type is not compatible with '~=' operator."
            ));
        }
        equals.ok_or(format!("Can't convert String '{rhs}' to {kind}"))
    }

    // ---- The rest

    fn enable(&mut self, state: Toggle, fail_if_noop: bool, io: &mut Io) -> i32 {
        let new = toggled(state, self.enabled);
        if new == self.enabled {
            return noop(io, fail_if_noop, if new { "Already enabled" } else { "Already disabled" });
        }
        self.enabled = new;
        if new {
            for window in self.tree.all_windows() {
                if self.tree.is_floating(window) {
                    self.remember_floating_size(window);
                }
            }
        }
        self.activate_mode(new.then_some(MAIN_MODE));
        OK
    }

    fn run_callback(&mut self, callback: Callback, every_window: bool, env: &Env, target: &Focus, io: &mut Io) -> i32 {
        match (callback, target.window) {
            (Callback::WindowDetected, _) if every_window => {
                let mut windows = self.tree.all_windows();
                windows.sort_by_key(|x| self.tree.win(*x).id);
                windows.into_iter().fold(OK, |_, x| self.on_window_detected(env, io, x))
            }
            (Callback::WindowDetected, Some(window)) => self.on_window_detected(env, io, window),
            (Callback::WindowDetected, None) => io.fail(NO_WINDOW),
            (Callback::FocusChanged, _) => self.on_focus_changed(env, target),
            (Callback::FocusedMonitorChanged, _) => self.on_focused_monitor_changed(env, target),
        }
    }

    fn trigger_binding_command(&mut self, mode: &str, notation: &str, env: &Env, io: &mut Io) -> i32 {
        let Some(bindings) = self.config.modes.get(mode) else {
            let modes: Vec<_> = self.config.modes.keys().cloned().collect();
            return io.fail(format!("Mode '{mode}' doesn't exist. Available modes: {}", modes.join(",")));
        };
        match bindings.values().find(|x| x.notation == notation).map(|x| x.commands.clone()) {
            Some(commands) => self.run_shell(&commands, env, io),
            None => io.fail(format!("Binding '{notation}' is not presented in mode '{mode}'")),
        }
    }

    fn debug_windows(&mut self, command: &Command, env: &Env, io: &mut Io) -> i32 {
        if let Some(id) = command.window_id {
            let Some(window) = self.window_node(id) else {
                return io.fail(format!("Can't find window with the specified window-id: {id}"));
            };
            let info = self.window_debug_info(window);
            io.out(info + "\n");
            return io.out(DISCLAIMER);
        }
        match std::mem::take(&mut self.debug_windows) {
            DebugWindows::Recording(log) => {
                io.out(log.into_iter().map(|x| x.1).collect::<Vec<_>>().join("\n\n"));
                io.out(format!("\n{DISCLAIMER}\n"));
                io.out("Debug session finished\n")
            }
            DebugWindows::Off => {
                self.debug_windows = DebugWindows::Recording(vec![]);
                io.out(
                    "Debug windows session has started\n\
                    1. Focus the problematic window\n\
                    2. Run 'nospace debug-windows' once again to finish the session and get the results",
                );
                // Make sure that the terminal window that started the recording is recorded first
                let Some(target) = self.target(command, env, io) else { return FAIL };
                if let Some(window) = target.window {
                    self.record_window(window);
                }
                OK
            }
            DebugWindows::Aborted => {
                io.out(format!(
                    "Recording of the previous session was aborted after {DEBUG_WINDOWS_LIMIT} windows has been focused\n\
                    Run the command one more time to start new debug session"
                ));
                FAIL
            }
        }
    }

    fn config_command(&mut self, mode: &ConfigMode, json: bool, keys: bool, io: &mut Io) -> i32 {
        match mode {
            ConfigMode::ConfigPath => match &self.config_path {
                Some(path) => io.out(path.display().to_string()),
                None => io.fail("The built-in config is used. There is no config file"),
            },
            ConfigMode::MajorKeys => {
                let modes: Vec<_> = self.config.modes.keys().map(|x| format!("mode.{x}.binding")).collect();
                io.out(format!(".\nmode\n{}", modes.join("\n")))
            }
            ConfigMode::AllKeys => {
                let mut result = vec![];
                dump_keys(&self.config_map(), ".", &mut result);
                io.out(result.join("\n"))
            }
            ConfigMode::Get(key) => match get_key(&self.config_map(), key, json, keys) {
                Ok(it) => io.out(it),
                Err(message) => io.fail(message),
            },
        }
    }

    /// The part of the config that `config --get` knows
    fn config_map(&self) -> Value {
        let mut modes = serde_json::Map::new();
        for (name, bindings) in &self.config.modes {
            let commands = bindings.values().map(|x| (x.notation.clone(), x.commands.describe(&|x| x.describe()).into()));
            modes.insert(name.clone(), json!({ "binding": Value::Object(commands.collect()) }));
        }
        json!({ "mode": modes })
    }
}

fn dump_keys(value: &Value, path: &str, result: &mut Vec<String>) {
    result.push(path.into());
    if let Value::Object(map) = value {
        for (key, value) in map {
            let path = if path == "." { key.clone() } else { format!("{path}.{key}") };
            dump_keys(value, &path, result);
        }
    }
}

fn get_key(root: &Value, key: &str, json: bool, keys: bool) -> Res<String> {
    if key.is_empty() {
        return Err("Invalid empty key".into());
    }
    if key != "." && (key.contains("..") || key.ends_with('.')) {
        return Err(format!("Invalid key '{key}'"));
    }
    let mut value = root;
    for token in key.split('.').filter(|_| key != ".") {
        value = match value {
            Value::Object(map) => map.get(token).ok_or(format!("No value at key token '{token}'"))?,
            it => return Err(format!("Can't dereference scalar value '{}'", to_text(it))),
        };
    }
    let list;
    if keys {
        let Value::Object(map) = value else {
            return Err(format!("--keys flag cannot be applied to scalar object '{}'", to_text(value)));
        };
        list = Value::Array(map.keys().map(|x| x.clone().into()).collect());
        value = &list;
    }
    match value {
        it if json => Ok(pretty_json(it)),
        Value::Object(_) => Err("Complicated objects can be printed only with --json flag. \
            Alternatively, you can try to inspect keys of the object with --keys flag"
            .into()),
        Value::Array(list) => {
            let mut lines: Vec<_> = list.iter().map(to_text).collect();
            lines.sort();
            Ok(lines.join("\n"))
        }
        it => Ok(to_text(it)),
    }
}
