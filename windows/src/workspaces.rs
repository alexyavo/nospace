//! Workspaces and which monitors they are displayed on. Port of Workspace.swift and displaySetupAdaptation.swift

use crate::platform::Monitor;
use crate::tree::*;
use crate::util::*;
use crate::wm::Wm;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub struct Workspace {
    pub node: NodeId,
    /// Matters only while the workspace is invisible
    pub assigned_monitor: Option<String>,
    /// The orientation of the monitor that the tiling layout is arranged for
    pub layout_monitor_orientation: Option<Orientation>,
}

/// What a monitor looks like, as it was the last time it was connected
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub rect: Rect,
}

/// Workspace-to-monitor assignment as it was the last time the set of monitors was connected
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SetupMemory {
    /// Monitor -> workspace
    pub visible_workspaces: BTreeMap<String, String>,
    /// Workspace -> monitor
    pub workspace_monitors: BTreeMap<String, String>,
    /// Milliseconds since the epoch
    pub last_activated_at: u64,
}

pub fn setup_key(uuids: &[String]) -> String {
    uuids.join(" + ")
}

fn now_millis() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |x| x.as_millis() as u64)
}

impl Wm {
    fn connected(&self) -> Vec<String> {
        let mut result: Vec<_> = self.monitors.iter().map(|x| x.uuid.clone()).collect();
        result.sort();
        result
    }

    /// Creates the workspace if it doesn't exist. Returns its node
    pub fn workspace(&mut self, name: &str) -> NodeId {
        if let Some(it) = self.workspaces.get(name) {
            return it.node;
        }
        // Workspaces are deleted once they become empty. Bring them back to where they were
        let memory = self.display_setup.as_ref().and_then(|x| self.setup_memories.get(&setup_key(x)));
        let assigned_monitor = memory.and_then(|x| x.workspace_monitors.get(name)).cloned();
        let node = self.tree.create(Kind::Workspace(name.into()));
        self.workspaces.insert(name.into(), Workspace { node, assigned_monitor, layout_monitor_orientation: None });
        node
    }

    /// Sorted
    pub fn workspace_names(&self) -> Vec<String> {
        let mut names: Vec<_> = self.workspaces.keys().cloned().collect();
        names.sort_by_cached_key(|x| logical_segments(x));
        names
    }

    /// The node of an existing workspace. None if there is no such workspace, which means it's empty
    pub fn find_workspace(&self, name: &str) -> Option<NodeId> {
        self.workspaces.get(name).map(|x| x.node)
    }

    pub fn is_empty(&self, name: &str) -> bool {
        self.find_workspace(name).is_none_or(|x| self.tree.leaves(x).is_empty())
    }

    pub fn is_visible(&self, name: &str) -> bool {
        self.visible_on(name).is_some()
    }

    fn visible_on(&self, name: &str) -> Option<&String> {
        self.monitor_to_visible.iter().find(|x| x.1 == name).map(|x| x.0)
    }

    pub fn gc_workspaces(&mut self) {
        for name in self.config.persistent_workspaces.clone() {
            self.workspace(&name);
        }
        for name in self.workspaces.keys().cloned().collect::<Vec<_>>() {
            let keep = self.config.persistent_workspaces.contains(&name)
                || !self.is_empty(&name)
                || self.is_visible(&name)
                || self.focused.workspace == name;
            if !keep {
                let it = self.workspaces.remove(&name).unwrap();
                self.tree.delete(it.node);
            }
        }
    }

    // ---- Containers of a workspace

    fn find_container(&self, workspace: NodeId, kind: ContainerKind) -> Option<NodeId> {
        self.tree.children(workspace).iter().copied().find(|x| self.tree.container_kind(*x) == Some(kind))
    }

    pub fn root(&mut self, name: &str) -> NodeId {
        let node = self.workspace(name);
        if let Some(it) = self.find_container(node, ContainerKind::Tiling) {
            return it;
        }
        let monitor_orientation = self.workspace_monitor(name).orientation();
        let orientation = self.config.default_orientation.unwrap_or(monitor_orientation);
        self.workspaces.get_mut(name).unwrap().layout_monitor_orientation = Some(monitor_orientation);
        self.tree.create_tiling(orientation, self.config.default_layout, node, 1.0, LAST)
    }

    pub fn floating(&mut self, name: &str) -> NodeId {
        let node = self.workspace(name);
        let found = self.find_container(node, ContainerKind::Floating);
        found.unwrap_or_else(|| self.create_side_container(Kind::Floating, node))
    }

    pub fn fullscreen(&mut self, name: &str) -> NodeId {
        let node = self.workspace(name);
        let found = self.find_container(node, ContainerKind::Fullscreen);
        found.unwrap_or_else(|| self.create_side_container(Kind::Fullscreen, node))
    }

    /// An empty container must not become the most recent child, otherwise the workspace has no window to focus
    fn create_side_container(&mut self, kind: Kind, workspace: NodeId) -> NodeId {
        let mru = self.tree.mru_child(workspace);
        let id = self.tree.create_in(kind, workspace, 1.0, LAST);
        if let Some(mru) = mru {
            self.tree.mark_mru(mru);
        }
        id
    }

    pub fn floating_windows(&self, name: &str) -> Vec<NodeId> {
        let container = self.find_workspace(name).and_then(|x| self.find_container(x, ContainerKind::Floating));
        container.map(|x| self.tree.children(x).to_vec()).unwrap_or_default()
    }

    pub fn windows_of(&self, name: &str) -> Vec<NodeId> {
        self.find_workspace(name).map(|x| self.tree.leaves(x)).unwrap_or_default()
    }

    pub fn workspace_of(&self, node: NodeId) -> Option<String> {
        self.tree.workspace_name(node).map(Into::into)
    }

    pub fn bind_as_floating(&mut self, node: NodeId, workspace: &str) {
        let container = self.floating(workspace);
        self.tree.bind(node, container, WEIGHT_AUTO, LAST);
    }

    /// The tiling layout is arranged for a wide or for a tall monitor. Transposes it if the workspace is displayed on a
    /// monitor of the other kind, and it doesn't fit that monitor already
    pub fn fit_layout_orientation(&mut self, name: &str) {
        let root = self.root(name);
        let orientation = self.workspace_monitor(name).orientation();
        let arranged_for = self.workspaces[name].layout_monitor_orientation;
        if self.config.adapt_layout
            && arranged_for.is_some_and(|x| x != orientation)
            && self.tree.tiling(root).unwrap().0 != orientation
        {
            self.tree.transpose(root);
        }
        self.workspaces.get_mut(name).unwrap().layout_monitor_orientation = Some(orientation);
    }

    // ---- Monitors of workspaces

    pub fn force_assigned_monitor(&self, name: &str) -> Option<&Monitor> {
        self.config.force_assignment.get(name)?.iter().find_map(|x| self.resolve_monitor(x))
    }

    /// The monitor that the workspace is displayed on, or would be if it were visible
    pub fn workspace_monitor(&self, name: &str) -> &Monitor {
        if let Some(it) = self.force_assigned_monitor(name) {
            return it;
        }
        let workspace = self.workspaces.get(name);
        let Some(uuid) = self.visible_on(name).or(workspace.and_then(|x| x.assigned_monitor.as_ref())) else {
            return self.main_monitor();
        };
        if let Some(it) = self.monitor(uuid) {
            return it;
        }
        // The monitor is disconnected. Take the biggest one of the same orientation
        let profile = self.profiles.get(uuid).map(|x| x.rect.orientation());
        let orientation = profile.or(workspace.and_then(|x| x.layout_monitor_orientation));
        let mut candidates: Vec<_> = self.monitors.iter().filter(|x| Some(x.orientation()) == orientation).collect();
        if candidates.is_empty() {
            candidates = self.monitors.iter().collect();
        }
        let key = |x: &Monitor| (x.rect.w * x.rect.h, x.is_main as u8, -x.rect.x);
        candidates.into_iter().max_by(|a, b| key(a).partial_cmp(&key(b)).unwrap()).unwrap()
    }

    pub fn active_workspace(&mut self, uuid: &str) -> String {
        if let Some(it) = self.monitor_to_visible.get(uuid) {
            return it.clone();
        }
        self.rearrange();
        self.monitor_to_visible.get(uuid).cloned().unwrap_or_else(|| self.stub_workspace(uuid))
    }

    /// An invisible workspace that belongs to the monitor
    fn stub_workspace(&mut self, uuid: &str) -> String {
        if let Some(prev) = self.monitor_to_prev_visible.get(uuid).cloned() {
            self.workspace(&prev);
            let free = !self.is_visible(&prev) && self.force_assigned_monitor(&prev).is_none();
            if free && self.workspace_monitor(&prev).uuid == uuid {
                return prev;
            }
        }
        let names = self.workspace_names();
        let found = names.into_iter().find(|x| !self.is_visible(x) && self.workspace_monitor(x).uuid == uuid);
        found.unwrap_or_else(|| self.empty_unassigned_workspace())
    }

    fn empty_unassigned_workspace(&mut self) -> String {
        let is_free = |x: &String| {
            self.is_empty(x)
                && !self.is_visible(x)
                && !self.config.persistent_workspaces.contains(x)
                && self.force_assigned_monitor(x).is_none()
        };
        let name = (1..).map(|x: u64| x.to_string()).find(is_free).unwrap();
        self.workspace(&name);
        name
    }

    /// Displays the workspace on the monitor. The monitor that displayed it before gets another workspace.
    /// Fails if workspace-to-monitor-force-assignment doesn't allow it
    #[must_use]
    pub fn move_workspace(&mut self, name: &str, uuid: &str) -> bool {
        let prev = self.visible_on(name).cloned();
        if !self.set_active_workspace(uuid, name) {
            return false;
        }
        if let Some(prev) = prev.filter(|x| x != uuid) {
            let stub = self.stub_workspace(&prev);
            self.set_active_workspace(&prev, &stub);
        }
        true
    }

    pub fn set_active_workspace(&mut self, uuid: &str, name: &str) -> bool {
        self.workspace(name);
        let result = self.assign(uuid, name);
        if result {
            self.remember_setup(Some(name));
        }
        result
    }

    fn assign(&mut self, uuid: &str, name: &str) -> bool {
        if self.force_assigned_monitor(name).is_some_and(|x| x.uuid != uuid) {
            return false;
        }
        if let Some(prev_monitor) = self.visible_on(name).cloned() {
            self.monitor_to_visible.remove(&prev_monitor);
            self.monitor_to_prev_visible.insert(prev_monitor, name.into());
        }
        if let Some(prev) = self.monitor_to_visible.insert(uuid.into(), name.into()) {
            self.monitor_to_prev_visible.insert(uuid.into(), prev);
        }
        self.workspaces.get_mut(name).unwrap().assigned_monitor = Some(uuid.into());
        true
    }

    /// Notices connected, disconnected and moved monitors
    pub fn gc_monitors(&mut self) {
        self.refresh_monitors();
        self.update_profiles();
        let connected = self.connected();
        if self.monitor_to_visible.keys().ne(connected.iter()) || self.display_setup.as_ref() != Some(&connected) {
            self.rearrange();
        }
    }

    fn update_profiles(&mut self) {
        for x in &self.monitors {
            self.profiles.insert(x.uuid.clone(), Profile { name: x.name.clone(), rect: x.rect });
        }
    }

    fn rearrange(&mut self) {
        self.update_profiles();
        let connected = self.connected();
        let key = setup_key(&connected);
        let mut memory = None;
        if self.display_setup.as_ref() != Some(&connected) {
            if !self.setup_memories.contains_key(&key) {
                if let Some(it) = self.adapt_similar_setup() {
                    self.setup_memories.insert(key.clone(), it);
                }
            }
            let it = self.setup_memories.entry(key).or_default();
            it.last_activated_at = now_millis();
            memory = Some(it.clone());
        }
        self.display_setup = Some(connected.clone());
        let memory = memory.unwrap_or_default();
        for (name, monitor) in memory.workspace_monitors {
            if let Some(it) = self.workspaces.get_mut(&name).filter(|_| connected.contains(&monitor)) {
                it.assigned_monitor = Some(monitor);
            }
        }

        let old = std::mem::take(&mut self.monitor_to_visible);
        // Workspaces of disconnected monitors keep their assignment, so that they return once the monitor is reconnected
        for (monitor, name) in old.iter().filter(|x| !connected.contains(x.0)) {
            self.monitor_to_prev_visible.insert(monitor.clone(), name.clone());
        }
        // In the connection order, like on macOS
        let mut left: Vec<String> = self.monitors.iter().map(|x| x.uuid.clone()).collect();
        // The layout that the display setup had the last time it was active wins over what the monitors display now
        for source in [&memory.visible_workspaces, &old] {
            left.retain(|monitor| {
                let Some(name) = source.get(monitor).filter(|x| !self.is_visible(x)) else { return true };
                self.workspace(name);
                !self.assign(monitor, name)
            });
        }
        for monitor in left {
            let stub = self.stub_workspace(&monitor);
            if !self.assign(&monitor, &stub) {
                let stub = self.empty_unassigned_workspace();
                self.assign(&monitor, &stub);
            }
        }
        self.remember_setup(None);
    }

    fn remember_setup(&mut self, changed: Option<&str>) {
        // Don't attribute the assignment to the wrong display setup while the displays are changing
        let connected = self.connected();
        if self.display_setup.as_ref() != Some(&connected) {
            return;
        }
        let mut memory = self.setup_memories.remove(&setup_key(&connected)).unwrap_or_default();
        memory.visible_workspaces =
            self.monitor_to_visible.iter().filter(|x| connected.contains(x.0)).map(|(k, v)| (k.clone(), v.clone())).collect();
        for (name, workspace) in self.workspaces.iter().filter(|x| changed.is_none_or(|c| c == x.0)) {
            // Workspaces of disconnected monitors are displayed on approximated monitors. Don't remember them
            let monitor = self.visible_on(name).or(workspace.assigned_monitor.as_ref());
            if let Some(monitor) = monitor.filter(|x| connected.contains(x)) {
                memory.workspace_monitors.insert(name.clone(), monitor.clone());
            }
        }
        self.setup_memories.insert(setup_key(&connected), memory);
    }

    /// A set of monitors that has never been connected before gets the assignment of the most similar remembered one.
    /// See displaySetupAdaptation.swift for the reasoning
    fn adapt_similar_setup(&self) -> Option<SetupMemory> {
        let key = setup_key(&self.connected());
        let profile = |uuid: &str| (uuid.to_string(), self.profiles.get(uuid).cloned());
        let new = shapes(self.monitors.iter().map(|x| profile(&x.uuid)).collect());
        let candidates = self.setup_memories.iter().filter(|x| *x.0 != key && !x.1.visible_workspaces.is_empty());
        let mut candidates: Vec<_> = candidates
            .map(|(key, memory)| {
                let old = shapes(key.split(" + ").map(profile).collect());
                (best_matching(&old, &new), std::cmp::Reverse(memory.last_activated_at), key, memory)
            })
            .collect();
        candidates.sort_by(|a, b| a.0.0.total_cmp(&b.0.0).then(a.1.cmp(&b.1)).then(a.2.cmp(b.2)));
        let ((_, pairs), _, _, memory) = candidates.into_iter().next()?;
        let new_monitor = |old: &String| pairs.iter().find(|x| x.0 == *old).map(|x| x.1.clone());
        Some(SetupMemory {
            visible_workspaces: memory
                .visible_workspaces
                .iter()
                .filter_map(|(monitor, name)| Some((new_monitor(monitor)?, name.clone())))
                .collect(),
            workspace_monitors: memory
                .workspace_monitors
                .iter()
                .filter_map(|(name, monitor)| Some((name.clone(), new_monitor(monitor)?)))
                .collect(),
            last_activated_at: 0,
        })
    }
}

struct Shape {
    uuid: String,
    profile: Option<Profile>,
    /// From left to right
    position: Option<usize>,
}

fn shapes(monitors: Vec<(String, Option<Profile>)>) -> Vec<Shape> {
    let mut sorted: Vec<_> = monitors.iter().filter_map(|x| Some((x.1.as_ref()?.rect, &x.0))).collect();
    sorted.sort_by(|a, b| (a.0.x, a.0.y).partial_cmp(&(b.0.x, b.0.y)).unwrap());
    let order: Vec<_> = sorted.into_iter().map(|x| x.1.clone()).collect();
    let position = |uuid: &String| order.iter().position(|x| x == uuid);
    monitors.into_iter().map(|(uuid, profile)| Shape { position: position(&uuid), uuid, profile }).collect()
}

type Matching = (f64, Vec<(String, String)>);

/// Pairs as many monitors as possible, with the lowest total cost
fn best_matching(old: &[Shape], new: &[Shape]) -> Matching {
    // Workspaces of an old monitor without a pair are displayed on another monitor, which is fine.
    // A connected monitor without a pair gets no workspaces, it's the last resort
    let unpaired = if old.len() > new.len() {
        (old.len() - new.len()) as f64 * 2.0
    } else {
        (new.len() - old.len()) as f64 * 5.0
    };
    fn visit(old: &[Shape], new: &[&Shape], cost: f64, pairs: &mut Vec<(String, String)>, best: &mut Matching) {
        if cost >= best.0 {
            return;
        }
        let Some((first, rest)) = old.split_first() else {
            *best = (cost, pairs.clone());
            return;
        };
        for (i, candidate) in new.iter().enumerate() {
            let mut new = new.to_vec();
            new.remove(i);
            pairs.push((first.uuid.clone(), candidate.uuid.clone()));
            visit(rest, &new, cost + pair_cost(first, candidate), pairs, best);
            pairs.pop();
        }
        if old.len() > new.len() {
            visit(rest, new, cost, pairs, best);
        }
    }
    let mut best = (f64::INFINITY, vec![]);
    visit(old, &new.iter().collect::<Vec<_>>(), unpaired, &mut vec![], &mut best);
    best
}

fn pair_cost(old: &Shape, new: &Shape) -> f64 {
    if old.uuid == new.uuid {
        return 0.0;
    }
    let (Some(a), Some(b)) = (&old.profile, &new.profile) else { return 2.0 };
    let mut cost = 1.0;
    if (a.rect.w < a.rect.h) != (b.rect.w < b.rect.h) {
        cost += 4.0;
    }
    cost += (a.rect.w / b.rect.w).ln().abs() + (a.rect.h / b.rect.h).ln().abs();
    if a.name != b.name {
        cost += 0.5;
    }
    if let (Some(a), Some(b)) = (old.position, new.position) {
        cost += 0.05 * a.abs_diff(b) as f64;
    }
    cost
}
