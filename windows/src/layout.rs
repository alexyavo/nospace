//! Puts the windows where the tree says. Port of layoutRecursive.swift

use crate::platform::Monitor;
use crate::tree::*;
use crate::util::*;
use crate::wm::{ResolvedGaps, Wm};

struct Context {
    monitor: Monitor,
    gaps: ResolvedGaps,
    padded: Rect,
    /// The most recent tiling window. Only it can be fullscreen
    mru: Option<NodeId>,
}

impl Wm {
    pub fn layout_workspaces(&mut self) {
        if !self.enabled {
            for name in self.workspace_names() {
                self.show_windows(&name);
                self.layout_workspace(&name);
            }
            return;
        }
        let monitors: Vec<_> = self.monitors.iter().map(|x| x.uuid.clone()).collect();
        for uuid in monitors {
            let name = self.active_workspace(&uuid);
            self.fit_layout_orientation(&name);
            self.layout_workspace(&name);
            self.show_windows(&name);
        }
        // Hide after the new windows are shown, otherwise the desktop flashes
        for name in self.workspace_names() {
            if !self.is_visible(&name) {
                for window in self.windows_of(&name) {
                    self.platform.hide(self.tree.win(window).id);
                }
            }
        }
    }

    fn show_windows(&self, name: &str) {
        for window in self.windows_of(name) {
            self.platform.show(self.tree.win(window).id);
        }
    }

    pub fn layout_workspace(&mut self, name: &str) {
        if self.is_empty(name) {
            return;
        }
        let monitor = self.workspace_monitor(name).clone();
        let padded = self.padded_rect(&monitor);
        let root = self.root(name);
        let context = Context { gaps: self.gaps(&monitor), mru: self.tree.mru_window(root), monitor, padded };
        self.layout_node(root, padded, padded, &context);
        for window in self.floating_windows(name) {
            self.layout_floating(window, name, &context);
        }
    }

    fn layout_node(&mut self, id: NodeId, rect: Rect, virt: Rect, context: &Context) {
        let node = self.tree.node_mut(id);
        node.physical = Some(rect);
        node.virt = Some(virt);
        let Some((orientation, layout)) = self.tree.tiling(id) else {
            return self.layout_window(id, rect, context);
        };
        match layout {
            Layout::Tiles => self.layout_tiles(id, orientation, rect, virt, context),
            Layout::Accordion => self.layout_accordion(id, orientation, rect, virt, context),
        }
    }

    fn layout_window(&mut self, id: NodeId, rect: Rect, context: &Context) {
        let window_id = self.tree.win(id).id;
        if self.manipulated_window == Some(window_id) {
            return;
        }
        if self.tree.win(id).fullscreen && context.mru == Some(id) {
            self.tree.node_mut(id).physical = None;
            self.apply_fullscreen(id, context);
        } else {
            self.tree.win_mut(id).fullscreen = false;
            self.platform.set_rect(window_id, rect);
        }
    }

    fn apply_fullscreen(&mut self, id: NodeId, context: &Context) {
        let window = self.tree.win(id);
        let rect = if window.no_outer_gaps { context.monitor.visible_rect } else { context.padded };
        self.platform.set_rect(window.id, rect);
    }

    fn layout_floating(&mut self, id: NodeId, workspace: &str, context: &Context) {
        let node = self.tree.node_mut(id);
        node.physical = None;
        node.virt = None;
        let window_id = self.tree.win(id).id;
        if self.manipulated_window == Some(window_id) {
            return;
        }
        if let Some(rect) = self.platform.rect(window_id) {
            let current = self.monitor_at(rect.center()).clone();
            if self.monitor_to_visible.get(&current.uuid).is_none_or(|x| x != workspace) {
                // The workspace has moved to another monitor
                let (from, to) = (current.visible_rect, context.monitor.visible_rect);
                let x = to.x + (rect.x - from.x) / from.w * to.w;
                let y = to.y + (rect.y - from.y) / from.h * to.h;
                let x = clamp(x, to.x, (to.max_x() - rect.w).max(to.x));
                let y = clamp(y, to.y, (to.max_y() - rect.h).max(to.y));
                self.platform.set_rect(window_id, Rect::new(x, y, rect.w, rect.h));
            }
        }
        if self.tree.win(id).fullscreen {
            self.apply_fullscreen(id, context);
            self.tree.win_mut(id).fullscreen = false;
        }
    }

    fn layout_tiles(&mut self, id: NodeId, o: Orientation, rect: Rect, virt: Rect, context: &Context) {
        let children = self.tree.children(id).to_vec();
        if children.is_empty() {
            return;
        }
        let sum: f64 = children.iter().map(|x| self.tree.node(*x).weight).sum();
        let delta = (rect.dimension(o) - sum) / children.len() as f64;
        let raw_gap = context.gaps.inner(o);
        let mut offset = 0.0;
        let mut virt_offset = 0.0;
        for (i, child) in children.iter().enumerate() {
            let node = self.tree.node_mut(*child);
            node.weight += delta;
            let weight = node.weight;
            let is_last = i == children.len() - 1;
            // Gaps. Consider 4 cases: a single child, the first one, the last one, and the others
            let start_gap = if i == 0 { 0.0 } else { raw_gap / 2.0 };
            let end_gap = if is_last { 0.0 } else { raw_gap / 2.0 };
            let start = offset + start_gap;
            let size = weight - start_gap - end_gap;
            let slice = |r: Rect, start: f64, size: f64| match o {
                Orientation::H => Rect::new(r.x + start, r.y, size, r.h),
                Orientation::V => Rect::new(r.x, r.y + start, r.w, size),
            };
            self.layout_node(*child, slice(rect, start, size), slice(virt, virt_offset, weight), context);
            offset += weight;
            virt_offset += weight;
        }
    }

    fn layout_accordion(&mut self, id: NodeId, o: Orientation, rect: Rect, virt: Rect, context: &Context) {
        let children = self.tree.children(id).to_vec();
        let Some(mru) = self.tree.mru_child(id) else { return };
        let mru = children.iter().position(|x| *x == mru).unwrap();
        let p = (self.config.accordion_padding as f64 * context.monitor.scale).round();
        for (i, child) in children.iter().enumerate() {
            let (left, right) = match i {
                _ if children.len() == 1 => (0.0, 0.0),
                0 => (0.0, p),
                _ if i == children.len() - 1 => (p, 0.0),
                _ if i + 1 == mru => (0.0, 2.0 * p),
                _ if i == mru + 1 => (2.0 * p, 0.0),
                _ => (p, p),
            };
            let shrink = |r: Rect| match o {
                Orientation::H => Rect::new(r.x + left, r.y, r.w - left - right, r.h),
                Orientation::V => Rect::new(r.x, r.y + left, r.w, r.h - left - right),
            };
            self.layout_node(*child, shrink(rect), shrink(virt), context);
        }
    }
}
