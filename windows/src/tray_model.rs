//! What the tray icon shows. Port of TrayMenuModel.swift and MenuBar.swift

use crate::config::MAIN_MODE;
use crate::tree::*;
use crate::wm::Wm;

#[derive(Clone, Debug, PartialEq)]
pub enum MenuItem {
    Text(String),
    Workspace { name: String, title: String, focused: bool },
    Window { id: WindowId, title: String, focused: bool },
}

const TITLE_LENGTH: usize = 60;

impl Wm {
    fn mode_prefix(&self) -> String {
        match &self.mode {
            Some(mode) if mode != MAIN_MODE => {
                format!("({}) ", mode.chars().next().unwrap_or(' ').to_uppercase())
            }
            _ => String::new(),
        }
    }

    pub fn tray_text(&self) -> String {
        if !self.enabled {
            return "nospace is disabled".into();
        }
        let monitors = self.sorted_monitors();
        let describe = |uuid: &str| {
            let name = self.monitor_to_visible.get(uuid)?;
            let has_fullscreen = self.windows_of(name).iter().any(|x| self.tree.win(*x).fullscreen);
            let text = if has_fullscreen { format!("[{name}]") } else { name.clone() };
            let is_marked = monitors.len() > 1 && *name == self.focused.workspace;
            Some(if is_marked { format!("*{text}") } else { text })
        };
        let names: Vec<_> = monitors.iter().filter_map(|x| describe(&x.uuid)).collect();
        self.mode_prefix() + &names.join(" │ ")
    }

    pub fn tray_menu(&self) -> Vec<MenuItem> {
        let mut items = vec![];
        let focus = self.focus();
        for name in self.workspace_names() {
            let is_focused = name == focus.workspace;
            let windows = self.windows_of(&name);
            if !windows.is_empty() || is_focused || self.config.show_empty_workspaces_in_menu {
                let mark = if self.is_visible(&name) && !is_focused { " (visible)" } else { "" };
                items.push(MenuItem::Workspace { title: format!("{name}{mark}"), name, focused: is_focused });
            }
            for window in windows {
                let win = self.tree.win(window);
                let title = window_title(&win.app.name, &self.platform.title(win.id));
                items.push(MenuItem::Window { id: win.id, title, focused: focus.window == Some(window) });
            }
        }
        items
    }
}

/// "App — Title", without the repetition of the app name in the title
fn window_title(app: &str, title: &str) -> String {
    let mut title = title.trim();
    for separator in [" - ", " — ", " – "] {
        title = title.strip_suffix(&format!("{separator}{app}")).unwrap_or(title);
        title = title.strip_prefix(&format!("{app}{separator}")).unwrap_or(title);
    }
    if title.is_empty() || title == app {
        return app.into();
    }
    let short: String = title.chars().take(TITLE_LENGTH).collect();
    let dots = if short.len() < title.len() { "…" } else { "" };
    format!("{app} — {short}{dots}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles() {
        assert_eq!(window_title("Firefox", "Rust - Firefox"), "Firefox — Rust");
        assert_eq!(window_title("Firefox", "Firefox"), "Firefox");
        assert_eq!(window_title("a", &"b".repeat(61)), format!("a — {}…", "b".repeat(60)));
    }
}
