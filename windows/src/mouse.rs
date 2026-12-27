//! Dragging and resizing of tiling windows with the mouse, focus-follows-mouse.
//! Port of moveWithMouse.swift, resizeWithMouse.swift and focusFollowsMouse.swift

use crate::tree::*;
use crate::util::*;
use crate::wm::Wm;

impl Wm {
    pub fn begin_drag(&mut self, id: WindowId) {
        self.drag = self.platform.rect(id).filter(|_| self.enabled && self.window_node(id).is_some()).map(|x| (id, x));
    }

    /// The dragged window has moved. Returns true if other windows must be arranged
    pub fn continue_drag(&mut self) -> bool {
        let Some((id, start)) = self.drag else { return false };
        let (Some(window), Some(rect)) = (self.window_node(id), self.platform.rect(id)) else { return false };
        if rect == start && self.manipulated_window.is_none() {
            return false;
        }
        // Resizing keeps the opposite edges where they are
        let same = |a: f64, b: f64| (a - b).abs() <= 1.0;
        let x_fixed = same(rect.x, start.x) || same(rect.max_x(), start.max_x());
        let y_fixed = same(rect.y, start.y) || same(rect.max_y(), start.max_y());
        let resized = !same(rect.w, start.w) || !same(rect.h, start.h);
        if resized && x_fixed && y_fixed {
            self.resize_with_mouse(window, start, rect)
        } else {
            self.move_with_mouse(window)
        }
    }

    pub fn end_drag(&mut self) {
        if let Some((id, _)) = self.drag.take() {
            // Dragging a tiling window to the edge of the screen must not maximize it
            if self.window_node(id).is_some_and(|x| self.tree.tiling_parent(x).is_some()) {
                self.ignored_maximize.insert(id, std::time::Instant::now());
            }
        }
        self.manipulated_window = None;
        self.weights_before_resize.clear();
        self.refresh();
    }

    fn move_with_mouse(&mut self, window: NodeId) -> bool {
        self.closed_windows = Default::default();
        match self.tree.parent_kind(window) {
            Some(ContainerKind::Floating) => {
                let Some(rect) = self.platform.rect(self.tree.win(window).id) else { return false };
                let monitor = self.monitor_at(rect.center()).uuid.clone();
                let target = self.active_workspace(&monitor);
                if self.workspace_of(window).as_ref() != Some(&target) {
                    self.bind_as_floating(window, &target);
                    self.focus_window(window);
                }
                false
            }
            Some(ContainerKind::Tiling) => self.move_tiling_with_mouse(window),
            _ => false,
        }
    }

    fn move_tiling_with_mouse(&mut self, window: NodeId) -> bool {
        self.manipulated_window = Some(self.tree.win(window).id);
        self.tree.node_mut(window).physical = None;
        let mouse = self.platform.cursor();
        let monitor = self.monitor_at(mouse).uuid.clone();
        let workspace = self.active_workspace(&monitor);
        let root = self.root(&workspace);
        let target = self.tiling_window_at(mouse, root).filter(|x| *x != window);
        if self.workspace_of(window).as_ref() != Some(&workspace) {
            let place = target.and_then(|x| {
                let parent = self.tree.tiling_parent(x)?;
                let orientation = self.tree.tiling(parent)?.0;
                let center = self.tree.node(x).physical?.center();
                let is_after = mouse.projection(orientation) >= center.projection(orientation);
                Some((parent, self.tree.index(x) + is_after as usize))
            });
            let (parent, index) = place.unwrap_or((root, 0));
            self.tree.bind(window, parent, WEIGHT_AUTO, index);
            self.focus_window(window);
            return true;
        }
        if let Some(target) = target {
            self.tree.swap_windows(window, target);
        }
        target.is_some()
    }

    /// The tiling window at the point, according to the layout
    pub fn tiling_window_at(&self, p: Point, id: NodeId) -> Option<NodeId> {
        let Some((_, layout)) = self.tree.tiling(id) else { return Some(id) };
        let child = match layout {
            Layout::Tiles => {
                let contains = |x: &NodeId| self.tree.node(*x).physical.is_some_and(|x| x.contains(p));
                self.tree.children(id).iter().copied().find(contains)?
            }
            Layout::Accordion => self.tree.mru_child(id)?,
        };
        self.tiling_window_at(p, child)
    }

    fn resize_with_mouse(&mut self, window: NodeId, start: Rect, rect: Rect) -> bool {
        self.closed_windows = Default::default();
        if self.tree.tiling_parent(window).is_none() {
            return false;
        }
        let mut changed = false;
        for (direction, diff) in [
            (Direction::Left, start.x - rect.x),
            (Direction::Down, rect.max_y() - start.max_y()),
            (Direction::Up, start.y - rect.y),
            (Direction::Right, rect.max_x() - start.max_x()),
        ] {
            let found = self.tree.closest_parent(window, direction, Some(Layout::Tiles));
            let Some((parent, index)) = found.filter(|_| diff.abs() > 5.0) else { continue };
            let orientation = direction.orientation();
            let ancestors = self.tree.with_parents(window).into_iter().take_while(|x| *x != parent).collect::<Vec<_>>();
            for node in ancestors {
                let tiles = Some((orientation, Layout::Tiles));
                if self.tree.parent(node).and_then(|x| self.tree.tiling(x)) == tiles {
                    let weight = self.weight_before_resize(node, orientation) + diff;
                    self.tree.node_mut(node).weight = weight;
                }
            }
            let children = self.tree.children(parent).to_vec();
            let siblings = if direction.is_positive() { &children[index + 1..] } else { &children[..index] };
            for sibling in siblings {
                let weight = self.weight_before_resize(*sibling, orientation) - diff / siblings.len() as f64;
                self.tree.node_mut(*sibling).weight = weight;
            }
            changed = true;
        }
        self.manipulated_window = Some(self.tree.win(window).id);
        changed
    }

    fn weight_before_resize(&mut self, node: NodeId, orientation: Orientation) -> f64 {
        let it = self.tree.node(node);
        let weight = it.virt.map_or(it.weight, |x| x.dimension(orientation));
        *self.weights_before_resize.entry(node).or_insert(weight)
    }

    /// A click on an empty workspace of another monitor focuses the workspace.
    /// Returns true if the focus has changed
    pub fn click(&mut self, p: Point) -> bool {
        if !self.enabled {
            return false;
        }
        let Some(monitor) = self.monitors.iter().find(|x| x.visible_rect.contains(p)) else { return false };
        let uuid = monitor.uuid.clone();
        let name = self.active_workspace(&uuid);
        // Windows focuses clicked windows itself
        name != self.focused.workspace && self.is_empty(&name) && self.focus_workspace(&name)
    }

    /// focus-follows-mouse. `window` is what is really under the mouse
    pub fn hover(&mut self, window: Option<WindowId>) -> bool {
        if !self.enabled || !self.config.focus_follows_mouse || self.drag.is_some() {
            return false;
        }
        let Some(window) = window.and_then(|x| self.window_node(x)) else { return false };
        let visible = self.workspace_of(window).is_some_and(|x| self.is_visible(&x));
        if !visible || self.focus().window == Some(window) {
            return false;
        }
        self.focus_window(window)
    }
}
