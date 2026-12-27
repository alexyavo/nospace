//! `--format` and `--json` of the query commands. Port of format.swift and formatToJson.swift

use crate::args::*;
use crate::tree::*;
use crate::util::*;
use crate::wm::Wm;
use serde_json::Value;

#[derive(Clone, Debug)]
pub enum Obj {
    Window(NodeId),
    Workspace(String),
    App(App),
    /// UUID
    Monitor(String),
}

impl Obj {
    fn kind(&self) -> ObjKind {
        match self {
            Obj::Window(_) => ObjKind::Window,
            Obj::Workspace(_) => ObjKind::Workspace,
            Obj::App(_) => ObjKind::App,
            Obj::Monitor(_) => ObjKind::Monitor,
        }
    }
}

#[derive(Debug)]
pub enum ExpansionError {
    /// The object has no such property
    Unknown(String),
    Other(String),
}

impl ExpansionError {
    pub fn message(&self) -> &str {
        match self {
            ExpansionError::Unknown(s) | ExpansionError::Other(s) => s,
        }
    }
}

pub fn to_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        it => it.to_string(),
    }
}

impl Wm {
    pub fn expand_var(&self, var: Var, obj: &Obj) -> Result<Value, ExpansionError> {
        match var {
            "newline" => return Ok("\n".into()),
            "tab" => return Ok("\t".into()),
            "right-padding" => {
                let message = "'right-padding' interpolation variable cannot be expanded";
                return Err(ExpansionError::Other(message.into()));
            }
            _ => {}
        }
        // Expand properties of the related objects
        match obj {
            Obj::Window(w) if WORKSPACE_VARS.contains(&var) || MONITOR_VARS.contains(&var) => {
                let null = if WORKSPACE_VARS.contains(&var) { "NULL-WORKSPACE" } else { "NULL-MONITOR" };
                let workspace = self.workspace_of(*w);
                return workspace.map_or(Ok(null.into()), |x| self.expand_var(var, &Obj::Workspace(x)));
            }
            Obj::Window(w) if APP_VARS.contains(&var) => {
                return self.expand_var(var, &Obj::App(self.tree.win(*w).app.clone()));
            }
            Obj::Workspace(name) if MONITOR_VARS.contains(&var) => {
                return self.expand_var(var, &Obj::Monitor(self.workspace_monitor(name).uuid.clone()));
            }
            _ => {}
        }
        let value = match (obj, var) {
            (Obj::Window(w), "window-id") => self.tree.win(*w).id.into(),
            (Obj::Window(w), "window-is-fullscreen") => self.tree.win(*w).fullscreen.into(),
            (Obj::Window(w), "window-title") => self.platform.title(self.tree.win(*w).id).into(),
            (Obj::Window(w), "window-layout" | "window-parent-container-layout") => {
                let Some(parent) = self.tree.parent(*w) else {
                    return Err(ExpansionError::Other("NULL-PARENT".into()));
                };
                match self.tree.container_kind(parent) {
                    Some(ContainerKind::Tiling) => self.layout_of(parent).into(),
                    Some(ContainerKind::Floating) => "floating".into(),
                    Some(ContainerKind::Fullscreen) => "macos_native_fullscreen".into(),
                    Some(ContainerKind::Minimized) => "macos_native_minimized".into(),
                    None => return Err(ExpansionError::Other("Not possible".into())),
                }
            }
            (Obj::Workspace(name), "workspace") => name.clone().into(),
            (Obj::Workspace(name), "workspace-is-visible") => self.is_visible(name).into(),
            (Obj::Workspace(name), "workspace-is-focused") => (self.focused.workspace == *name).into(),
            (Obj::Workspace(name), "workspace-root-container-layout") => match self.existing_root(name) {
                Some(root) => self.layout_of(root).into(),
                None => {
                    let monitor = self.workspace_monitor(name).orientation();
                    let orientation = self.config.default_orientation.unwrap_or(monitor);
                    layout_name(orientation, self.config.default_layout).into()
                }
            },
            (Obj::Monitor(uuid), "monitor-id") => match self.monitor_number(uuid) {
                0 => "NULL-MONITOR-ID".into(),
                number => number.into(),
            },
            (Obj::Monitor(uuid), "monitor-appkit-nsscreen-screens-id") => {
                self.monitors.iter().position(|x| x.uuid == *uuid).map_or(0, |x| x + 1).into()
            }
            (Obj::Monitor(uuid), "monitor-name") => self.monitor(uuid).map_or("", |x| &x.name).into(),
            (Obj::Monitor(uuid), "monitor-is-main") => self.monitor(uuid).is_some_and(|x| x.is_main).into(),
            (Obj::App(app), "app-bundle-id") => app.id.clone().into(),
            (Obj::App(app), "app-name") => app.name.clone().into(),
            (Obj::App(app), "app-pid") => app.pid.into(),
            (Obj::App(app), "app-exec-path" | "app-bundle-path") => app.path.clone().into(),
            _ => {
                let vars = prefix_lines(&available_vars(obj.kind()).join("\n"), "  ");
                let message = format!("Unknown interpolation variable '{var}'. Possible values:\n{vars}");
                return Err(ExpansionError::Unknown(message));
            }
        };
        Ok(value)
    }

    fn layout_of(&self, container: NodeId) -> &'static str {
        let (orientation, layout) = self.tree.tiling(container).unwrap();
        layout_name(orientation, layout)
    }

    /// One line per object, with the columns aligned
    pub fn format(&self, objs: &[Obj], format: &Format) -> Result<Vec<String>, Vec<ExpansionError>> {
        let mut table: Vec<Vec<String>> = vec![];
        for obj in objs {
            let mut line = vec![String::new()];
            let mut errors = vec![];
            for token in format {
                match token {
                    FormatToken::Var("right-padding") => line.push(String::new()),
                    FormatToken::Literal(s) => line.last_mut().unwrap().push_str(s),
                    FormatToken::Var(var) => match self.expand_var(var, obj) {
                        Ok(it) => line.last_mut().unwrap().push_str(&to_text(&it)),
                        Err(e) => errors.push(e),
                    },
                }
            }
            if !errors.is_empty() {
                return Err(errors);
            }
            table.push(line);
        }
        let columns = table.first().map_or(0, |x| x.len());
        let width = |column: usize| table.iter().map(|x| x[column].chars().count()).max().unwrap_or(0);
        // Everything but the last column is padded
        let widths: Vec<_> = (0..columns).map(|x| if x + 1 < columns { width(x) } else { 0 }).collect();
        let pad = |line: &Vec<String>| line.iter().zip(&widths).map(|(cell, width)| format!("{cell:width$}")).collect();
        Ok(table.iter().map(pad).collect())
    }

    pub fn format_json(&self, objs: &[Obj], format: &Format, is_default_format: bool) -> Res<String> {
        let mut list = vec![];
        for obj in objs {
            let mut map = serde_json::Map::new();
            for token in format {
                match token {
                    FormatToken::Var("right-padding") if is_default_format => {}
                    FormatToken::Literal(_) => {}
                    FormatToken::Var(var) => {
                        let value = self.expand_var(var, obj).map_err(|e| e.message().to_string())?;
                        map.insert(var.to_string(), value);
                    }
                }
            }
            list.push(Value::Object(map));
        }
        Ok(pretty_json(&Value::Array(list)))
    }
}

/// Prints JSON the way that Swift does. Scripts may depend on it
pub fn pretty_json(value: &Value) -> String {
    fn print(value: &Value, indent: usize, result: &mut String) {
        let pad = "  ".repeat(indent + 1);
        let (open, close, items): (_, _, Vec<(Option<&String>, &Value)>) = match value {
            Value::Array(it) => ('[', ']', it.iter().map(|x| (None, x)).collect()),
            Value::Object(it) => ('{', '}', it.iter().map(|x| (Some(x.0), x.1)).collect()),
            it => return result.push_str(&it.to_string()),
        };
        result.push(open);
        result.push('\n');
        for (i, (key, item)) in items.iter().enumerate() {
            if i > 0 {
                result.push_str(",\n");
            }
            result.push_str(&pad);
            if let Some(key) = key {
                result.push_str(&Value::String(key.to_string()).to_string());
                result.push_str(" : ");
            }
            print(item, indent + 1, result);
        }
        result.push('\n');
        result.push_str(&"  ".repeat(indent));
        result.push(close);
    }
    let mut result = String::new();
    print(value, 0, &mut result);
    result
}
