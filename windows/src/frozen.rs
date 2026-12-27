//! Snapshots of the layout. They bring the windows back to their places after a restart of nospace, and after all
//! windows have disappeared for a moment. Port of tree/frozen

use crate::tree::*;
use crate::util::*;
use crate::wm::Wm;
use crate::workspaces::{Profile, SetupMemory};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct World {
    pub workspaces: Vec<FrozenWorkspace>,
    /// Monitor -> its visible workspace
    pub visible: BTreeMap<String, String>,
    pub window_ids: BTreeSet<WindowId>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrozenWorkspace {
    pub name: String,
    pub monitor: String,
    pub root: Option<FrozenNode>,
    pub floating: Vec<WindowId>,
    pub fullscreen: Vec<WindowId>,
    pub layout_monitor_orientation: Option<Orientation>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FrozenNode {
    Container { orientation: Orientation, layout: Layout, weight: f64, children: Vec<FrozenNode> },
    Window { id: WindowId, weight: f64 },
}

const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PersistentState {
    pub version: u32,
    /// Window ids are valid only within the logon session
    pub session: String,
    pub world: World,
    pub focused_workspace: String,
    pub focused_window: Option<WindowId>,
    pub setup_memories: BTreeMap<String, SetupMemory>,
    pub profiles: BTreeMap<String, Profile>,
}

impl FrozenNode {
    fn weight(&self) -> f64 {
        match self {
            FrozenNode::Container { weight, .. } | FrozenNode::Window { weight, .. } => *weight,
        }
    }

    fn without_dead(self, alive: &BTreeSet<WindowId>) -> Option<FrozenNode> {
        match self {
            FrozenNode::Window { id, .. } => alive.contains(&id).then_some(self),
            FrozenNode::Container { orientation, layout, weight, children } => {
                let children = children.into_iter().filter_map(|x| x.without_dead(alive)).collect();
                Some(FrozenNode::Container { orientation, layout, weight, children })
            }
        }
    }
}

impl Wm {
    fn freeze_node(&self, id: NodeId) -> FrozenNode {
        let weight = self.tree.node(id).weight;
        match self.tree.tiling(id) {
            None => FrozenNode::Window { id: self.tree.win(id).id, weight },
            Some((orientation, layout)) => {
                let children = self.tree.children(id).iter().map(|x| self.freeze_node(*x)).collect();
                FrozenNode::Container { orientation, layout, weight, children }
            }
        }
    }

    pub fn freeze_world(&self) -> World {
        let ids = |nodes: Vec<NodeId>| nodes.into_iter().map(|x| self.tree.win(x).id).collect::<Vec<_>>();
        let freeze = |name: String| {
            let root = self.existing_root(&name);
            let floating = self.floating_windows(&name);
            let is_fullscreen = |x: &NodeId| self.tree.parent_kind(*x) == Some(ContainerKind::Fullscreen);
            FrozenWorkspace {
                monitor: self.workspace_monitor(&name).uuid.clone(),
                root: root.map(|x| self.freeze_node(x)),
                floating: ids(floating),
                fullscreen: ids(self.windows_of(&name).into_iter().filter(is_fullscreen).collect()),
                layout_monitor_orientation: self.workspaces[&name].layout_monitor_orientation,
                name,
            }
        };
        let names: Vec<_> = self.workspace_names().into_iter().filter(|x| !self.is_empty(x)).collect();
        World {
            window_ids: names.iter().flat_map(|x| ids(self.windows_of(x))).collect(),
            workspaces: names.into_iter().map(freeze).collect(),
            visible: self.monitor_to_visible.clone(),
        }
    }

    /// Call before the window is forgotten
    pub fn remember_closed_windows(&mut self) {
        // Many windows may disappear one after another. Keep the first snapshot, it has them all
        let is_known = |x: &NodeId| self.closed_windows.window_ids.contains(&self.tree.win(*x).id);
        if !self.tree.all_windows().iter().all(is_known) {
            self.closed_windows = self.freeze_world();
        }
    }

    /// Returns false if the window is really new
    pub fn restore_closed_windows(&mut self, window: WindowId) -> bool {
        if !self.closed_windows.window_ids.contains(&window) {
            return false;
        }
        self.restore_world(&self.closed_windows.clone());
        true
    }

    pub fn restore_world(&mut self, world: &World) {
        for frozen in &world.workspaces {
            let name = &frozen.name;
            self.workspace(name);
            if self.monitor(&frozen.monitor).is_some() {
                self.set_active_workspace(&frozen.monitor, name);
            }
            for id in frozen.floating.iter().chain(&frozen.fullscreen) {
                if let Some(window) = self.window_node(*id) {
                    self.bind_as_floating(window, name);
                }
            }
            let Some(root) = &frozen.root else { continue };
            let prev_root = self.root(name);
            let node = self.find_workspace(name).unwrap();
            let orphans = self.tree.leaves(prev_root);
            self.tree.unbind(prev_root);
            let is_complete = self.restore_node(root, node, LAST);
            self.root(name);
            self.workspaces.get_mut(name).unwrap().layout_monitor_orientation = frozen.layout_monitor_orientation;
            for window in orphans {
                if self.tree.with_parents(window).contains(&prev_root) {
                    self.relayout_window(window, name, true);
                }
            }
            self.tree.delete(prev_root);
            if !is_complete {
                break;
            }
        }
        for (monitor, name) in &world.visible {
            if self.monitor(monitor).is_some() {
                self.set_active_workspace(monitor, name);
            }
        }
    }

    /// Returns false if some window doesn't exist (yet)
    fn restore_node(&mut self, frozen: &FrozenNode, parent: NodeId, index: usize) -> bool {
        match frozen {
            FrozenNode::Window { id, weight } => {
                let window = self.window_node(*id);
                if let Some(window) = window {
                    self.tree.bind(window, parent, *weight, index);
                }
                window.is_some()
            }
            FrozenNode::Container { orientation, layout, children, .. } => {
                let id = self.tree.create_tiling(*orientation, *layout, parent, frozen.weight(), index);
                // Don't stop on the first missing window, the others should still get their places
                children.iter().fold(true, |result, x| self.restore_node(x, id, LAST) && result)
            }
        }
    }

    // ---- Restarts

    pub fn persistent_state(&self, session: &str) -> PersistentState {
        PersistentState {
            version: VERSION,
            session: session.into(),
            world: self.freeze_world(),
            focused_workspace: self.focused.workspace.clone(),
            focused_window: self.focus().window.map(|x| self.tree.win(x).id),
            setup_memories: self.setup_memories.clone(),
            profiles: self.profiles.clone(),
        }
    }

    /// The part that must be loaded before the workspaces are assigned to monitors
    pub fn load_display_setups(&mut self, state: &PersistentState) {
        self.setup_memories = state.setup_memories.clone();
        self.profiles = state.profiles.clone();
    }

    /// Returns false if there is nothing to restore
    pub fn restore_state(&mut self, state: PersistentState, session: &str) -> bool {
        if state.version != VERSION || state.session != session {
            return false;
        }
        let alive: BTreeSet<_> = self.tree.all_windows().into_iter().map(|x| self.tree.win(x).id).collect();
        let mut world = state.world;
        world.window_ids.retain(|x| alive.contains(x));
        if world.window_ids.is_empty() {
            return false;
        }
        for workspace in &mut world.workspaces {
            workspace.root = workspace.root.take().and_then(|x| x.without_dead(&alive));
            workspace.floating.retain(|x| alive.contains(x));
            workspace.fullscreen.retain(|x| alive.contains(x));
        }
        self.restore_world(&world);
        let window = state.focused_window.and_then(|x| self.window_node(x));
        if !window.is_some_and(|x| self.focus_window(x)) {
            self.focus_workspace(&state.focused_workspace);
        }
        true
    }
}
