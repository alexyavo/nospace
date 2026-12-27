//! The state of the window manager. Its methods are spread over the modules by topic

use crate::args::MonitorDescription;
use crate::config::*;
use crate::focus::*;
use crate::platform::*;
use crate::session::DebugWindows;
use crate::tree::*;
use crate::util::*;
use crate::workspaces::*;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::time::Instant;

pub struct Wm {
    pub platform: Box<dyn Platform>,
    pub tree: Tree,
    /// Global container of minimized windows
    pub minimized: NodeId,
    pub config: Config,
    /// None is the built-in config
    pub config_path: Option<PathBuf>,
    /// --config-path
    pub forced_config_path: Option<PathBuf>,
    pub config_warnings: bool,
    /// None while disabled
    pub mode: Option<String>,
    /// `enable off` stops the window management
    pub enabled: bool,
    pub is_startup: bool,

    // workspaces.rs
    pub monitors: Vec<Monitor>,
    pub workspaces: BTreeMap<String, Workspace>,
    pub monitor_to_visible: BTreeMap<String, String>,
    pub monitor_to_prev_visible: BTreeMap<String, String>,
    pub profiles: BTreeMap<String, Profile>,
    pub display_setup: Option<Vec<String>>,
    pub setup_memories: BTreeMap<String, SetupMemory>,

    // focus.rs
    pub focused: FrozenFocus,
    pub last_known_focus: FrozenFocus,
    pub prev_focus: Option<FrozenFocus>,
    pub prev_workspace: Option<(String, Instant)>,
    pub focus_callback_guard: bool,
    pub last_known_native_focus: Option<WindowId>,
    /// Windows that the rules have placed on an unfocused workspace, and when it happened
    pub placed_away: HashMap<WindowId, Instant>,
    pub pending_launches: HashMap<String, PendingLaunch>,

    // session.rs
    /// Just created windows, which often start maximized. They get tiled anyway
    pub ignored_maximize: HashMap<WindowId, Instant>,
    pub closed_windows: crate::frozen::World,
    pub debug_windows: DebugWindows,
    pub next_window_layout: Option<crate::args::LayoutDescription>,

    // mouse.rs
    /// The window that is being moved or resized with the mouse, and its original position
    pub drag: Option<(WindowId, Rect)>,
    pub manipulated_window: Option<WindowId>,
    pub weights_before_resize: HashMap<NodeId, f64>,
}

pub struct ResolvedGaps {
    pub inner_vertical: f64,
    pub inner_horizontal: f64,
    pub left: f64,
    pub bottom: f64,
    pub top: f64,
    pub right: f64,
}

impl ResolvedGaps {
    pub fn inner(&self, o: Orientation) -> f64 {
        if o == Orientation::H { self.inner_horizontal } else { self.inner_vertical }
    }
}

impl Wm {
    pub fn new(platform: Box<dyn Platform>, config: Config) -> Wm {
        let mut tree = Tree::default();
        let minimized = tree.create(Kind::Minimized);
        let mut wm = Wm {
            platform,
            tree,
            minimized,
            config,
            config_path: None,
            forced_config_path: None,
            config_warnings: false,
            mode: Some(MAIN_MODE.into()),
            enabled: true,
            is_startup: false,
            monitors: vec![],
            workspaces: BTreeMap::new(),
            monitor_to_visible: BTreeMap::new(),
            monitor_to_prev_visible: BTreeMap::new(),
            profiles: BTreeMap::new(),
            display_setup: None,
            setup_memories: BTreeMap::new(),
            focused: FrozenFocus::default(),
            last_known_focus: FrozenFocus::default(),
            prev_focus: None,
            prev_workspace: None,
            focus_callback_guard: false,
            last_known_native_focus: None,
            placed_away: HashMap::new(),
            pending_launches: HashMap::new(),
            ignored_maximize: HashMap::new(),
            closed_windows: Default::default(),
            debug_windows: Default::default(),
            next_window_layout: None,
            drag: None,
            manipulated_window: None,
            weights_before_resize: HashMap::new(),
        };
        wm.refresh_monitors();
        wm
    }

    /// Displays the first workspaces and focuses the main monitor. The remembered display setups must be loaded before
    pub fn init_workspaces(&mut self) {
        self.gc_workspaces(); // Creates the persistent ones
        let main = self.main_monitor().uuid.clone();
        self.focused.workspace = self.active_workspace(&main);
        self.gc_workspaces();
        self.focused = self.freeze_focus(&self.workspace_focus(&self.focused.workspace.clone()));
        self.last_known_focus = self.focused.clone();
    }

    pub fn refresh_monitors(&mut self) {
        let monitors = self.platform.monitors();
        // There can be no monitors at all for a moment, e.g. while they wake up. Pretend that nothing has changed
        if !monitors.is_empty() {
            self.monitors = monitors;
        } else if self.monitors.is_empty() {
            let rect = Rect::new(0.0, 0.0, 1920.0, 1080.0);
            let (uuid, name) = ("none".to_string(), "none".to_string());
            self.monitors = vec![Monitor { uuid, name, rect, visible_rect: rect, is_main: true, scale: 1.0 }];
        }
    }

    // ---- Monitors

    pub fn main_monitor(&self) -> &Monitor {
        self.monitors.iter().find(|x| x.is_main).unwrap_or(&self.monitors[0])
    }

    /// From left to right
    pub fn sorted_monitors(&self) -> Vec<&Monitor> {
        let mut result: Vec<_> = self.monitors.iter().collect();
        result.sort_by(|a, b| (a.rect.x, a.rect.y).partial_cmp(&(b.rect.x, b.rect.y)).unwrap());
        result
    }

    pub fn monitor(&self, uuid: &str) -> Option<&Monitor> {
        self.monitors.iter().find(|x| x.uuid == uuid)
    }

    /// 1-based, from left to right. 0 if the monitor isn't connected
    pub fn monitor_number(&self, uuid: &str) -> usize {
        self.sorted_monitors().iter().position(|x| x.uuid == uuid).map_or(0, |x| x + 1)
    }

    /// The monitor that contains the point, otherwise the closest one
    pub fn monitor_at(&self, p: Point) -> &Monitor {
        let distance = |x: &Monitor| if x.rect.contains(p) { -1.0 } else { x.rect.distance(p) };
        self.monitors.iter().min_by(|a, b| distance(a).total_cmp(&distance(b))).unwrap()
    }

    pub fn resolve_monitor(&self, description: &MonitorDescription) -> Option<&Monitor> {
        let sorted = self.sorted_monitors();
        match description {
            MonitorDescription::SequenceNumber(number) => sorted.get(number - 1).copied(),
            MonitorDescription::Main => sorted.into_iter().find(|x| x.is_main),
            MonitorDescription::Secondary if sorted.len() == 2 => sorted.into_iter().find(|x| !x.is_main),
            MonitorDescription::Secondary => None,
            MonitorDescription::Pattern(regex) => sorted.into_iter().find(|x| regex.matches(&x.name)),
        }
    }

    /// Gaps in physical pixels. The config is in the units that the display scaling applies to
    pub fn gaps(&self, monitor: &Monitor) -> ResolvedGaps {
        let get = |value: &Dynamic| {
            let value = match value {
                Dynamic::Constant(it) => *it,
                Dynamic::PerMonitor(rules, default) => {
                    let matches = |x: &&(MonitorDescription, i64)| {
                        self.resolve_monitor(&x.0).is_some_and(|x| x.uuid == monitor.uuid)
                    };
                    rules.iter().find(matches).map_or(*default, |x| x.1)
                }
            };
            (value as f64 * monitor.scale).round()
        };
        let gaps = &self.config.gaps;
        ResolvedGaps {
            inner_vertical: get(&gaps.inner_vertical),
            inner_horizontal: get(&gaps.inner_horizontal),
            left: get(&gaps.left),
            bottom: get(&gaps.bottom),
            top: get(&gaps.top),
            right: get(&gaps.right),
        }
    }

    /// The area for tiling windows
    pub fn padded_rect(&self, monitor: &Monitor) -> Rect {
        let gaps = self.gaps(monitor);
        let r = monitor.visible_rect;
        Rect::new(r.x + gaps.left, r.y + gaps.top, r.w - gaps.left - gaps.right, r.h - gaps.top - gaps.bottom)
    }

    pub fn window_node(&self, id: WindowId) -> Option<NodeId> {
        self.tree.by_window_id(id)
    }
}
