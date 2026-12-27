//! The window tree. Nodes live in an arena and refer to each other by id
//!
//! Workspace -> root tiling container -> nested tiling containers -> windows
//!           -> floating container -> windows
//!           -> native fullscreen container -> windows
//! Minimized windows live in a global container outside of the workspaces

use crate::util::*;
use std::collections::HashMap;

/// HWND. The upper half of 64-bit window handles is always zero
pub type WindowId = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(u32);

/// Take the average weight of the siblings
pub const WEIGHT_AUTO: f64 = -1.0;
pub const LAST: usize = usize::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerKind {
    Tiling,
    Floating,
    Fullscreen,
    Minimized,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    pub pid: u32,
    /// Lower-case name of the executable. Plays the role of the bundle id
    pub id: String,
    pub name: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub id: WindowId,
    pub app: App,
    /// Floats by default
    pub dialog: bool,
    /// `fullscreen` command, not the native one
    pub fullscreen: bool,
    pub no_outer_gaps: bool,
    pub last_floating_size: Option<(f64, f64)>,
    /// Set while the window is minimized or natively fullscreen: where it was before
    pub prev_parent: Option<ContainerKind>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Workspace(String),
    Tiling { orientation: Orientation, layout: Layout },
    Floating,
    Fullscreen,
    Minimized,
    Window(Window),
}

#[derive(Clone, Debug)]
pub struct Node {
    pub kind: Kind,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    /// The most recent one is the last
    mru: Vec<NodeId>,
    /// The size along the orientation of the parent
    pub weight: f64,
    /// Where the layout has put the node
    pub physical: Option<Rect>,
    /// Same, but without gaps
    pub virt: Option<Rect>,
}

/// Where a node was
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub parent: NodeId,
    pub weight: f64,
    pub index: usize,
}

#[derive(Default)]
pub struct Tree {
    nodes: HashMap<NodeId, Node>,
    windows: HashMap<WindowId, NodeId>,
    next: u32,
}

impl Tree {
    pub fn create(&mut self, kind: Kind) -> NodeId {
        self.next += 1;
        let id = NodeId(self.next);
        if let Kind::Window(w) = &kind {
            self.windows.insert(w.id, id);
        }
        let node = Node { kind, parent: None, children: vec![], mru: vec![], weight: 1.0, physical: None, virt: None };
        self.nodes.insert(id, node);
        id
    }

    pub fn create_in(&mut self, kind: Kind, parent: NodeId, weight: f64, index: usize) -> NodeId {
        let id = self.create(kind);
        self.bind(id, parent, weight, index);
        id
    }

    pub fn create_tiling(&mut self, orientation: Orientation, layout: Layout, parent: NodeId, weight: f64, index: usize) -> NodeId {
        self.create_in(Kind::Tiling { orientation, layout }, parent, weight, index)
    }

    /// Unbinds and forgets the node with all its descendants
    pub fn delete(&mut self, id: NodeId) {
        self.unbind(id);
        let mut stack = vec![id];
        while let Some(id) = stack.pop() {
            if let Some(node) = self.nodes.remove(&id) {
                if let Kind::Window(w) = &node.kind {
                    self.windows.remove(&w.id);
                }
                stack.extend(node.children);
            }
        }
    }

    pub fn contains(&self, id: NodeId) -> bool {
        self.nodes.contains_key(&id)
    }
    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[&id]
    }
    pub fn node_mut(&mut self, id: NodeId) -> &mut Node {
        self.nodes.get_mut(&id).unwrap()
    }
    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.node(id).parent
    }
    pub fn children(&self, id: NodeId) -> &[NodeId] {
        &self.node(id).children
    }

    // ---- Kinds

    pub fn by_window_id(&self, id: WindowId) -> Option<NodeId> {
        self.windows.get(&id).copied()
    }
    pub fn all_windows(&self) -> Vec<NodeId> {
        self.windows.values().copied().collect()
    }
    pub fn window(&self, id: NodeId) -> Option<&Window> {
        match &self.node(id).kind {
            Kind::Window(w) => Some(w),
            _ => None,
        }
    }
    /// The node must be a window
    pub fn win(&self, id: NodeId) -> &Window {
        self.window(id).expect("not a window")
    }
    pub fn win_mut(&mut self, id: NodeId) -> &mut Window {
        match &mut self.node_mut(id).kind {
            Kind::Window(w) => w,
            _ => panic!("not a window"),
        }
    }
    pub fn is_window(&self, id: NodeId) -> bool {
        self.window(id).is_some()
    }
    pub fn tiling(&self, id: NodeId) -> Option<(Orientation, Layout)> {
        match self.node(id).kind {
            Kind::Tiling { orientation, layout } => Some((orientation, layout)),
            _ => None,
        }
    }
    pub fn is_tiling(&self, id: NodeId) -> bool {
        self.tiling(id).is_some()
    }
    pub fn set_layout(&mut self, id: NodeId, layout: Layout) {
        if let Kind::Tiling { layout: it, .. } = &mut self.node_mut(id).kind {
            *it = layout;
        }
    }
    pub fn set_orientation(&mut self, id: NodeId, orientation: Orientation) {
        if let Kind::Tiling { orientation: it, .. } = &mut self.node_mut(id).kind {
            *it = orientation;
        }
    }
    pub fn container_kind(&self, id: NodeId) -> Option<ContainerKind> {
        match self.node(id).kind {
            Kind::Tiling { .. } => Some(ContainerKind::Tiling),
            Kind::Floating => Some(ContainerKind::Floating),
            Kind::Fullscreen => Some(ContainerKind::Fullscreen),
            Kind::Minimized => Some(ContainerKind::Minimized),
            Kind::Workspace(_) | Kind::Window(_) => None,
        }
    }
    pub fn parent_kind(&self, id: NodeId) -> Option<ContainerKind> {
        self.container_kind(self.parent(id)?)
    }
    /// The parent if it's a tiling container
    pub fn tiling_parent(&self, id: NodeId) -> Option<NodeId> {
        self.parent(id).filter(|x| self.is_tiling(*x))
    }
    pub fn is_floating(&self, id: NodeId) -> bool {
        self.parent_kind(id) == Some(ContainerKind::Floating)
    }

    // ---- Structure

    pub fn bind(&mut self, id: NodeId, parent: NodeId, weight: f64, index: usize) -> Option<Place> {
        debug_assert!(id != parent && !self.parents(parent).contains(&id));
        let prev = self.unbind(id);
        let weight = if weight != WEIGHT_AUTO {
            weight
        } else if self.is_tiling(parent) && !self.children(parent).is_empty() {
            let children = self.children(parent);
            children.iter().map(|x| self.node(*x).weight).sum::<f64>() / children.len() as f64
        } else {
            1.0
        };
        let siblings = &mut self.node_mut(parent).children;
        siblings.insert(index.min(siblings.len()), id);
        let node = self.node_mut(id);
        node.parent = Some(parent);
        node.weight = weight;
        self.mark_mru(id);
        prev
    }

    pub fn unbind(&mut self, id: NodeId) -> Option<Place> {
        let parent = self.parent(id)?;
        let index = self.index(id);
        let node = self.node_mut(parent);
        node.children.remove(index);
        node.mru.retain(|x| *x != id);
        let node = self.node_mut(id);
        node.parent = None;
        Some(Place { parent, weight: node.weight, index })
    }

    pub fn bind_at(&mut self, id: NodeId, place: Place) {
        self.bind(id, place.parent, place.weight, place.index);
    }

    /// Index among siblings
    pub fn index(&self, id: NodeId) -> usize {
        let parent = self.parent(id).expect("unbound node");
        self.children(parent).iter().position(|x| *x == id).unwrap()
    }

    pub fn mark_mru(&mut self, id: NodeId) {
        let mut id = id;
        while let Some(parent) = self.parent(id) {
            let mru = &mut self.node_mut(parent).mru;
            mru.retain(|x| *x != id);
            mru.push(id);
            id = parent;
        }
    }

    pub fn mru_child(&self, id: NodeId) -> Option<NodeId> {
        let node = self.node(id);
        node.mru.last().or(node.children.last()).copied()
    }

    /// The most recent one is the first
    pub fn children_by_recency(&self, id: NodeId) -> Vec<NodeId> {
        self.node(id).mru.iter().rev().copied().collect()
    }

    /// Follows the most recent children down to a window. May end in an empty container
    pub fn mru_window(&self, id: NodeId) -> Option<NodeId> {
        let mut id = id;
        while !self.is_window(id) {
            id = self.mru_child(id)?;
        }
        Some(id)
    }

    /// Ancestors, the closest one is the first
    pub fn parents(&self, id: NodeId) -> Vec<NodeId> {
        std::iter::successors(self.parent(id), |x| self.parent(*x)).collect()
    }
    pub fn with_parents(&self, id: NodeId) -> Vec<NodeId> {
        std::iter::successors(Some(id), |x| self.parent(*x)).collect()
    }

    /// All windows of the subtree in the depth-first order
    pub fn leaves(&self, id: NodeId) -> Vec<NodeId> {
        if self.is_window(id) {
            return vec![id];
        }
        self.children(id).iter().flat_map(|x| self.leaves(*x)).collect()
    }

    pub fn workspace_name(&self, id: NodeId) -> Option<&str> {
        self.with_parents(id).into_iter().find_map(|x| match &self.node(x).kind {
            Kind::Workspace(name) => Some(name.as_str()),
            _ => None,
        })
    }

    /// The closest ancestor (or the node itself) that has a neighbor in the direction.
    /// Returns its parent and its index in the parent
    pub fn closest_parent(&self, id: NodeId, direction: Direction, layout: Option<Layout>) -> Option<(NodeId, usize)> {
        for node in self.with_parents(id) {
            let parent = self.tiling_parent(node)?;
            let (orientation, parent_layout) = self.tiling(parent).unwrap();
            if orientation != direction.orientation() || layout.is_some_and(|x| x != parent_layout) {
                continue;
            }
            let index = self.index(node);
            if self.children(parent).get(index.wrapping_add_signed(direction.focus_offset())).is_some() {
                return Some((parent, index));
            }
        }
        None
    }

    /// Descends to the window that is closest to the opposite side of the direction.
    /// `None` if there are no windows
    pub fn leaf_snapped_to(&self, id: NodeId, direction: Direction) -> Option<NodeId> {
        if self.is_window(id) {
            return Some(id);
        }
        let (orientation, _) = self.tiling(id)?;
        let child = if orientation == direction.orientation() {
            let children = self.children(id);
            if direction.is_positive() { children.last() } else { children.first() }.copied()
        } else {
            self.mru_child(id)
        };
        self.leaf_snapped_to(child?, direction)
    }

    pub fn swap_windows(&mut self, a: NodeId, b: NodeId) {
        if a == b {
            return;
        }
        // Unbind in this order, so that the indices are right even if the windows are siblings
        let place_b = self.unbind(b);
        let place_a = self.unbind(a);
        if let Some(place) = place_a {
            self.bind_at(b, place);
        }
        if let Some(place) = place_b {
            self.bind_at(a, place);
        }
    }

    /// Changes the orientation of the container. If nested containers must have the opposite orientation, all the
    /// ancestors change too, because otherwise the normalization would undo the change
    pub fn change_orientation(&mut self, id: NodeId, orientation: Orientation, opposite_orientation: bool) {
        if self.tiling(id).is_none_or(|x| x.0 == orientation) {
            return;
        }
        self.set_orientation(id, orientation);
        if opposite_orientation {
            let mut orientation = orientation;
            for parent in self.parents(id).into_iter().take_while(|x| self.is_tiling(*x)).collect::<Vec<_>>() {
                orientation = orientation.opposite();
                self.set_orientation(parent, orientation);
            }
        }
    }

    /// Side by side <-> top to bottom, recursively
    pub fn transpose(&mut self, id: NodeId) {
        if let Some((orientation, _)) = self.tiling(id) {
            self.set_orientation(id, orientation.opposite());
            for child in self.children(id).to_vec() {
                self.transpose(child);
            }
        }
    }

    // ---- Normalizations

    pub fn normalize(&mut self, root: NodeId, flatten: bool, opposite_orientation: bool) {
        self.unbind_empty_and_flatten(root, flatten);
        if opposite_orientation {
            self.alternate_orientations(root);
        }
    }

    fn unbind_empty_and_flatten(&mut self, id: NodeId, flatten: bool) {
        let is_root = self.tiling_parent(id).is_none();
        if let (&[child], true) = (self.children(id), flatten) {
            if self.is_tiling(child) || !is_root {
                let parent = self.parent(id).unwrap();
                let mru = self.mru_child(parent);
                self.unbind(child);
                let place = self.unbind(id).unwrap();
                self.delete(id);
                self.bind_at(child, place);
                if self.is_tiling(child) {
                    self.unbind_empty_and_flatten(child, flatten);
                }
                // The child is the most recent one now. Give it back, unless the flattened container was the most recent
                if let Some(mru) = mru.filter(|x| *x != id) {
                    self.mark_mru(mru);
                }
                return;
            }
        }
        for child in self.children(id).to_vec() {
            if self.is_tiling(child) {
                self.unbind_empty_and_flatten(child, flatten);
            }
        }
        if self.children(id).is_empty() && !is_root {
            self.delete(id);
        }
    }

    fn alternate_orientations(&mut self, id: NodeId) {
        let Some((orientation, _)) = self.tiling(id) else { return };
        for child in self.children(id).to_vec() {
            if self.is_tiling(child) {
                self.set_orientation(child, orientation.opposite());
                self.alternate_orientations(child);
            }
        }
    }

    /// For tests and debugging, e.g. "h_tiles[1, v_accordion[2, 3]]"
    pub fn describe(&self, id: NodeId) -> String {
        let node = self.node(id);
        let name = match &node.kind {
            Kind::Window(w) => return w.id.to_string(),
            Kind::Workspace(_) => "workspace".into(),
            Kind::Tiling { orientation, layout } => layout_name(*orientation, *layout).to_string(),
            Kind::Floating => "floating".into(),
            Kind::Fullscreen => "fullscreen".into(),
            Kind::Minimized => "minimized".into(),
        };
        let children: Vec<_> = node.children.iter().map(|x| self.describe(*x)).collect();
        format!("{name}[{}]", children.join(", "))
    }
}

pub fn layout_name(orientation: Orientation, layout: Layout) -> &'static str {
    match (orientation, layout) {
        (Orientation::H, Layout::Tiles) => "h_tiles",
        (Orientation::V, Layout::Tiles) => "v_tiles",
        (Orientation::H, Layout::Accordion) => "h_accordion",
        (Orientation::V, Layout::Accordion) => "v_accordion",
    }
}
