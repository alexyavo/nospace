//! The config has the same format and the same diagnostics as on macOS (Sources/AppBundle/config)

use crate::args::*;
use crate::keys::*;
use crate::util::*;
use std::collections::{BTreeMap, HashMap};
use toml::Value;

pub const MAIN_MODE: &str = "main";
/// The same as on macOS, but the bindings use the Windows key instead of alt
pub const DEFAULT_CONFIG: &str = include_str!("../default-config.toml");

#[derive(Clone, Debug, PartialEq)]
pub enum Dynamic {
    Constant(i64),
    PerMonitor(Vec<(MonitorDescription, i64)>, i64),
}

impl Default for Dynamic {
    fn default() -> Self {
        Dynamic::Constant(0)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gaps {
    pub inner_vertical: Dynamic,
    pub inner_horizontal: Dynamic,
    pub left: Dynamic,
    pub bottom: Dynamic,
    pub top: Dynamic,
    pub right: Dynamic,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Binding {
    pub modifiers: Modifiers,
    pub key: Key,
    pub commands: Script,
    /// The canonical description. Identifies the binding in the mode
    pub id: String,
    /// As it's written in the config
    pub notation: String,
}

pub type Mode = BTreeMap<String, Binding>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LegacyMatcher {
    pub app_id: Option<String>,
    pub app_name: Option<Regex>,
    pub window_title: Option<Regex>,
    pub workspace: Option<String>,
    pub during_startup: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Matcher {
    Command(Script),
    Legacy(LegacyMatcher),
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindowDetectedCallback {
    pub matcher: Matcher,
    pub check_further_callbacks: bool,
    pub run: Script,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub after_startup: Script,
    pub on_focus_changed: Script,
    pub on_mode_changed: Script,
    pub on_focused_monitor_changed: Script,
    pub flatten_containers: bool,
    pub opposite_orientation: bool,
    pub default_layout: Layout,
    /// None is 'auto'
    pub default_orientation: Option<Orientation>,
    pub adapt_layout: bool,
    pub start_at_login: bool,
    pub auto_reload: bool,
    pub show_empty_workspaces_in_menu: bool,
    pub accordion_padding: i64,
    pub persistent_workspaces: Vec<String>,
    pub exec_on_workspace_change: Vec<String>,
    pub exec_env: BTreeMap<String, String>,
    pub focus_follows_mouse: bool,
    pub gaps: Gaps,
    pub force_assignment: BTreeMap<String, Vec<MonitorDescription>>,
    pub modes: BTreeMap<String, Mode>,
    pub on_window_detected: Vec<WindowDetectedCallback>,
}

fn inherited_env() -> BTreeMap<String, String> {
    if cfg!(test) {
        return [("PATH", "TEST_PATH"), ("INHERITED", "inherited")].map(|(k, v)| (k.into(), v.into())).into();
    }
    std::env::vars().collect()
}

impl Default for Config {
    fn default() -> Self {
        Config {
            after_startup: Script::Empty,
            on_focus_changed: Script::Empty,
            on_mode_changed: Script::Empty,
            on_focused_monitor_changed: Script::Empty,
            flatten_containers: true,
            opposite_orientation: true,
            default_layout: Layout::Tiles,
            default_orientation: None,
            adapt_layout: true,
            start_at_login: false,
            auto_reload: true,
            show_empty_workspaces_in_menu: false,
            accordion_padding: 30,
            persistent_workspaces: vec![],
            exec_on_workspace_change: vec![],
            exec_env: inherited_env(),
            focus_follows_mouse: false,
            gaps: Gaps::default(),
            force_assignment: BTreeMap::new(),
            modes: BTreeMap::new(),
            on_window_detected: vec![],
        }
    }
}

impl Config {
    /// The config that is used if the user doesn't have one
    pub fn built_in() -> Config {
        parse_config(DEFAULT_CONFIG).config
    }
}

#[derive(Clone, Debug, Default)]
pub struct ParsedConfig {
    pub config: Config,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    /// The file isn't valid TOML, there is nothing to apply
    pub fatal: bool,
}

impl ParsedConfig {
    pub fn fatal(message: String) -> Self {
        ParsedConfig {
            config: Config::built_in(),
            errors: vec![format!("[ERROR] {message}")],
            warnings: vec![],
            fatal: true,
        }
    }
}

fn type_name(v: &Value) -> &'static str {
    match v {
        Value::String(_) => "String",
        Value::Integer(_) => "Int",
        Value::Boolean(_) => "Bool",
        Value::Array(_) => "Array",
        Value::Table(_) => "Table",
        Value::Float(_) => "Double",
        Value::Datetime(_) => "Date",
    }
}

/// Collects the errors. The path is where the parser currently is
#[derive(Default)]
struct Ctx {
    errors: Vec<String>,
}

type Path<'a> = &'a str;

fn sub(path: Path, key: &str) -> String {
    if path.is_empty() { key.into() } else { format!("{path}.{key}") }
}

impl Ctx {
    fn error(&mut self, path: Path, message: impl AsRef<str>) {
        let prefix = if path.is_empty() { String::new() } else { format!("{path}: ") };
        self.errors.push(format!("[ERROR] {prefix}{}", message.as_ref()));
    }
    fn wrong_type(&mut self, path: Path, expected: &str, actual: &Value) {
        let message = format!("Expected type is '{expected}'. But actual type is '{}'", type_name(actual));
        self.error(path, message);
    }
    fn ok<T>(&mut self, path: Path, result: Res<T>) -> Option<T> {
        result.map_err(|e| self.error(path, e)).ok()
    }
    fn unknown_key(&mut self, path: Path) {
        self.error(path, if path.contains('.') || path.contains('[') { "Unknown key" } else { "Unknown top-level key" });
    }

    fn string<'v>(&mut self, path: Path, v: &'v Value) -> Option<&'v str> {
        let result = v.as_str();
        if result.is_none() {
            self.wrong_type(path, "String", v);
        }
        result
    }
    fn int(&mut self, path: Path, v: &Value) -> Option<i64> {
        let result = v.as_integer();
        if result.is_none() {
            self.wrong_type(path, "Int", v);
        }
        result
    }
    fn bool(&mut self, path: Path, v: &Value) -> Option<bool> {
        let result = v.as_bool();
        if result.is_none() {
            self.wrong_type(path, "Bool", v);
        }
        result
    }
    fn array<'v>(&mut self, path: Path, v: &'v Value) -> Option<&'v Vec<Value>> {
        let result = v.as_array();
        if result.is_none() {
            self.wrong_type(path, "Array", v);
        }
        result
    }
    fn table<'v>(&mut self, path: Path, v: &'v Value) -> Option<&'v toml::Table> {
        let result = v.as_table();
        if result.is_none() {
            self.wrong_type(path, "Table", v);
        }
        result
    }
    fn strings(&mut self, path: Path, v: &Value) -> Option<Vec<String>> {
        let mut result = Vec::new();
        for (i, x) in self.array(path, v)?.iter().enumerate() {
            result.push(self.string(&format!("{path}[{i}]"), x)?.to_string());
        }
        Some(result)
    }
    fn regex(&mut self, path: Path, v: &Value) -> Option<Regex> {
        let raw = self.string(path, v)?;
        self.ok(path, Regex::new(raw))
    }

    fn command(&mut self, path: Path, s: &str, allow_exec: bool) -> Script {
        self.ok(path, parse_script(s, allow_exec, false).map_err(|e| e.message())).unwrap_or_default()
    }

    fn commands(&mut self, path: Path, v: &Value) -> Script {
        match v {
            Value::String(s) => self.command(path, s, true),
            Value::Array(array) => {
                let mut result = Vec::new();
                for (i, x) in array.iter().enumerate() {
                    let path = format!("{path}[{i}]");
                    if let Some(s) = self.string(&path, x) {
                        result.push(self.command(&path, s, true));
                    }
                }
                Script::compound(result, Script::Seq)
            }
            _ => {
                let actual = type_name(v).to_lowercase();
                self.error(path, format!("Expected types are 'string' or 'array'. But actual type is '{actual}'"));
                Script::Empty
            }
        }
    }

    // ---- Sections

    fn exec(&mut self, path: Path, v: &Value) -> Option<BTreeMap<String, String>> {
        let env = inherited_env();
        let mut overridden = BTreeMap::new();
        let mut inherit = true;
        for (key, v) in self.table(path, v)? {
            let path = sub(path, key);
            match key.as_str() {
                "inherit-env-vars" => inherit = self.bool(&path, v).unwrap_or(true),
                "env-vars" => {
                    let Some(table) = self.table(&path, v) else { continue };
                    for (key, v) in table {
                        let path = sub(&path, key);
                        if key == "PWD" {
                            self.error(&path, "Changing 'PWD' is not allowed");
                        }
                        let Some(raw) = self.string(&path, v) else { continue };
                        // A variable can refer only to itself and to the variables that aren't overridden
                        let lookup = |name: &str| {
                            let found = env.iter().find(|x| x.0.eq_ignore_ascii_case(name))?;
                            let is_mutated = table.keys().any(|x| x.eq_ignore_ascii_case(name));
                            (!is_mutated || name.eq_ignore_ascii_case(key)).then(|| found.1.clone())
                        };
                        let mut result = String::new();
                        match interpolation_tokens(raw, '$') {
                            Ok(tokens) => {
                                for token in tokens {
                                    match token {
                                        RawToken::Literal(it) => result += &it,
                                        RawToken::Var(name) => match lookup(&name) {
                                            Some(it) => result += &it,
                                            None => self.error(&path, format!("Env variable '{name}' isn't presented in AeroSpace.app env vars, or not available for interpolation (because it's mutated)")),
                                        },
                                    }
                                }
                                overridden.insert(key.clone(), result);
                            }
                            Err(e) => self.error(&path, e),
                        }
                    }
                }
                _ => self.unknown_key(&path),
            }
        }
        let mut result = if inherit { env } else { BTreeMap::new() };
        for (key, value) in overridden {
            // Names of environment variables are case-insensitive on Windows
            result.retain(|k, _| !k.eq_ignore_ascii_case(&key));
            result.insert(key, value);
        }
        Some(result)
    }

    fn single_key<'v>(&mut self, path: &mut String, v: &'v Value, expected: Option<&str>) -> Option<(&'v String, &'v Value)> {
        let table = self.table(path, v)?;
        let entry = table.iter().next().filter(|x| table.len() == 1 && expected.is_none_or(|e| e == x.0));
        match entry {
            Some(entry) => {
                *path = sub(path, entry.0);
                Some(entry)
            }
            None => {
                let suffix = expected.map(|e| format!(" '{e}'")).unwrap_or_default();
                self.error(path, format!("The table is expected to have a single key{suffix}"));
                None
            }
        }
    }

    fn dynamic(&mut self, path: Path, v: &Value) -> Dynamic {
        let array = match v {
            Value::Integer(it) => return Dynamic::Constant(*it),
            Value::Array(it) => it,
            _ => {
                self.error(path, format!("Unsupported type: {}, expected: Int or array", type_name(v)));
                return Dynamic::default();
            }
        };
        let Some((last, rest)) = array.split_last() else {
            self.error(path, "The array must not be empty");
            return Dynamic::default();
        };
        let Some(default) = last.as_integer() else {
            self.error(path, "The last item in the array must be of type Int");
            return Dynamic::default();
        };
        if rest.is_empty() {
            self.error(path, "The array must contain at least one monitor pattern");
            return Dynamic::default();
        }
        let mut rules = Vec::new();
        for (i, v) in rest.iter().enumerate() {
            let mut path = format!("{path}[{i}]");
            let Some((_, v)) = self.single_key(&mut path, v, Some("monitor")) else { continue };
            let Some((pattern, v)) = self.single_key(&mut path, v, None) else { continue };
            let Some(monitor) = self.ok(&path, parse_monitor_description(pattern)) else { continue };
            match v.as_integer() {
                Some(v) => rules.push((monitor, v)),
                None => self.wrong_type(&path, "Int", v),
            }
        }
        Dynamic::PerMonitor(rules, default)
    }

    fn gaps(&mut self, path: Path, v: &Value) -> Gaps {
        let mut result = Gaps::default();
        for (group, v) in self.table(path, v).into_iter().flatten() {
            let path = sub(path, group);
            if group != "inner" && group != "outer" {
                self.unknown_key(&path);
                continue;
            }
            for (key, v) in self.table(&path, v).into_iter().flatten() {
                let path = sub(&path, key);
                let target = match (group.as_str(), key.as_str()) {
                    ("inner", "vertical") => &mut result.inner_vertical,
                    ("inner", "horizontal") => &mut result.inner_horizontal,
                    ("outer", "left") => &mut result.left,
                    ("outer", "bottom") => &mut result.bottom,
                    ("outer", "top") => &mut result.top,
                    ("outer", "right") => &mut result.right,
                    _ => {
                        self.unknown_key(&path);
                        continue;
                    }
                };
                *target = self.dynamic(&path, v);
            }
        }
        result
    }

    fn monitor_description(&mut self, path: Path, v: &Value) -> Option<MonitorDescription> {
        let raw = match v {
            Value::String(s) => s.clone(),
            Value::Integer(i) => i.to_string(),
            _ => {
                let actual = type_name(v).to_lowercase();
                self.error(path, format!("Expected types are 'string' or 'int'. But actual type is '{actual}'"));
                return None;
            }
        };
        self.ok(path, parse_monitor_description(&raw))
    }

    fn force_assignment(&mut self, path: Path, v: &Value) -> BTreeMap<String, Vec<MonitorDescription>> {
        let mut result = BTreeMap::new();
        for (workspace, v) in self.table(path, v).into_iter().flatten() {
            let path = sub(path, workspace);
            let monitors = match v {
                Value::Array(it) => {
                    it.iter().enumerate().filter_map(|(i, v)| self.monitor_description(&format!("{path}[{i}]"), v)).collect()
                }
                _ => self.monitor_description(&path, v).into_iter().collect(),
            };
            result.insert(workspace.clone(), monitors);
        }
        result
    }

    fn matcher(&mut self, path: Path, v: &Value) -> Matcher {
        let table = match v {
            Value::String(s) => return Matcher::Command(self.command(path, s, false)),
            Value::Table(it) => it,
            _ => {
                self.wrong_type(path, "String", v);
                return Matcher::Command(Script::Empty);
            }
        };
        let mut result = LegacyMatcher::default();
        for (key, v) in table {
            let path = sub(path, key);
            match key.as_str() {
                "app-id" => result.app_id = self.string(&path, v).map(Into::into),
                "workspace" => result.workspace = self.string(&path, v).map(Into::into),
                "app-name-regex-substring" => result.app_name = self.regex(&path, v),
                "window-title-regex-substring" => result.window_title = self.regex(&path, v),
                "during-aerospace-startup" => result.during_startup = self.bool(&path, v),
                _ => self.unknown_key(&path),
            }
        }
        Matcher::Legacy(result)
    }

    fn window_detected(&mut self, path: Path, v: &Value) -> Vec<WindowDetectedCallback> {
        let mut result = Vec::new();
        for (i, v) in self.array(path, v).into_iter().flatten().enumerate() {
            let path = format!("{path}[{i}]");
            let errors_before = self.errors.len();
            let mut matcher = Matcher::Command(Script::Empty);
            let mut check_further_callbacks = false;
            let mut run = None;
            for (key, v) in self.table(&path, v).into_iter().flatten() {
                let path = sub(&path, key);
                match key.as_str() {
                    "if" => matcher = self.matcher(&path, v),
                    "check-further-callbacks" => check_further_callbacks = self.bool(&path, v).unwrap_or(false),
                    "run" => run = Some(self.commands(&path, v)),
                    _ => self.unknown_key(&path),
                }
            }
            if matcher == Matcher::Command(Script::Empty) && !check_further_callbacks {
                self.error(
                    &path,
                    "Omitting 'if' is error prone. You can use `if = 'true'` to preserve the previous behavior.\n\
                     But heads up! You may have missed 'check-further-callbacks = true'",
                );
            }
            match run {
                None => self.error(&path, "'run' is mandatory key"),
                Some(run) if self.errors.len() == errors_before => {
                    result.push(WindowDetectedCallback { matcher, check_further_callbacks, run })
                }
                _ => {}
            }
        }
        result
    }

    fn key_mapping(&mut self, path: Path, v: &Value) -> HashMap<String, Key> {
        let mut preset = Preset::default();
        let mut custom = Vec::new();
        for (key, v) in self.table(path, v).into_iter().flatten() {
            let path = sub(path, key);
            match key.as_str() {
                "preset" => {
                    if let Some(raw) = self.string(&path, v) {
                        preset = self.ok(&path, parse_enum(raw, PRESETS)).unwrap_or_default();
                    }
                }
                "key-notation-to-key-code" => {
                    for (notation, v) in self.table(&path, v).into_iter().flatten() {
                        if notation.contains(char::is_whitespace) || notation.contains('-') {
                            self.error(&path, format!("'{notation}' is invalid key notation"));
                            continue;
                        }
                        let path = sub(&path, notation);
                        let Some(raw) = self.string(&path, v) else { continue };
                        match key_by_name(raw) {
                            Some(it) => custom.push((notation.clone(), it)),
                            None => self.error(&path, format!("'{raw}' is invalid key code")),
                        }
                    }
                }
                _ => self.unknown_key(&path),
            }
        }
        let mut result = preset_map(preset);
        result.extend(custom);
        result
    }

    fn modes(&mut self, path: Path, v: &Value, keys: &HashMap<String, Key>) -> BTreeMap<String, Mode> {
        let mut result = BTreeMap::new();
        let Some(table) = self.table(path, v) else { return result };
        for (name, v) in table {
            let path = sub(path, name);
            let mut mode = Mode::new();
            for (key, v) in self.table(&path, v).into_iter().flatten() {
                let path = sub(&path, key);
                if key != "binding" {
                    self.unknown_key(&path);
                    continue;
                }
                for (notation, v) in self.table(&path, v).into_iter().flatten() {
                    let path = sub(&path, notation);
                    let Some((modifiers, key)) = self.ok(&path, parse_binding(notation, keys)) else { continue };
                    let commands = self.commands(&path, v);
                    let id = modifiers.describe(key);
                    if mode.contains_key(&id) {
                        self.error(&path, format!("'{id}' Binding redeclaration"));
                    }
                    mode.insert(id.clone(), Binding { modifiers, key, commands, id, notation: notation.clone() });
                }
            }
            result.insert(name.clone(), mode);
        }
        if !result.contains_key(MAIN_MODE) {
            self.error(path, format!("Please specify '{MAIN_MODE}' mode"));
        }
        result
    }

    /// Floats and dates have no use in the config
    fn drop_unsupported(&mut self, path: Path, v: &mut Value) {
        let is_supported = |v: &Value| !matches!(v, Value::Float(_) | Value::Datetime(_));
        let report = |ctx: &mut Ctx, path: Path, v: &Value| ctx.error(path, format!("Unsupported TOML type: {}", type_name(v)));
        match v {
            Value::Table(table) => {
                for (key, v) in table.iter_mut() {
                    let path = sub(path, key);
                    if is_supported(v) { self.drop_unsupported(&path, v) } else { report(self, &path, v) }
                }
                table.retain(|_, v| is_supported(v));
            }
            Value::Array(array) => {
                for (i, v) in array.iter_mut().enumerate() {
                    let path = format!("{path}[{i}]");
                    if is_supported(v) { self.drop_unsupported(&path, v) } else { report(self, &path, v) }
                }
                array.retain(is_supported);
            }
            _ => {}
        }
    }
}

fn key_by_name(name: &str) -> Option<Key> {
    crate::keys::key(name)
}

pub fn parse_binding(raw: &str, keys: &HashMap<String, Key>) -> Res<(Modifiers, Key)> {
    let mut parts: Vec<_> = raw.split('-').filter(|x| !x.is_empty()).collect();
    let key = parts.pop();
    let mut modifiers = Modifiers::default();
    for part in parts {
        modifiers.0 |= Modifiers::parse(part).ok_or_else(|| format!("Can't parse modifiers in '{raw}' binding"))?;
    }
    let key = key.and_then(|x| keys.get(x)).ok_or_else(|| format!("Can't parse the key in '{raw}' binding"))?;
    Ok((modifiers, key))
}

fn syntax_error(raw: &str, e: toml::de::Error) -> String {
    let offset = e.span().map_or(0, |x| x.start.min(raw.len()));
    let line = raw.as_bytes()[..offset].iter().filter(|x| **x == b'\n').count() + 1;
    format!("(Line {line}) Syntax error: {}.", e.message().trim_end_matches('.'))
}

pub fn parse_config(raw: &str) -> ParsedConfig {
    let raw = raw.trim_start_matches('\u{feff}'); // Notepad likes to add it
    let mut root = match raw.parse::<toml::Table>() {
        Ok(it) => Value::Table(it),
        Err(e) => {
            let errors = vec![format!("[ERROR] {}", syntax_error(raw, e))];
            return ParsedConfig { errors, fatal: true, ..Default::default() };
        }
    };
    let mut ctx = Ctx::default();
    ctx.drop_unsupported("", &mut root);
    let root = root.as_table().unwrap();
    let mut c = Config::default();

    let mut version = 1;
    if let Some(v) = root.get("config-version") {
        match ctx.int("config-version", v) {
            Some(it @ 1..=2) => version = it,
            Some(_) => ctx.error("config-version", "config-version must be in [1, 2] range"),
            None => {}
        }
    }
    for (key, v) in root {
        let path = key.as_str();
        match path {
            "config-version" | "key-mapping" | "mode" => {} // Parsed separately
            "after-login-command" => {
                if v.as_array().is_none_or(|x| !x.is_empty()) {
                    ctx.error(path, "after-login-command is deprecated since AeroSpace 0.19.0. https://github.com/nikitabobko/AeroSpace/issues/1482");
                }
            }
            "after-startup-command" => c.after_startup = ctx.commands(path, v),
            "on-focus-changed" => c.on_focus_changed = ctx.commands(path, v),
            "on-mode-changed" => c.on_mode_changed = ctx.commands(path, v),
            "on-focused-monitor-changed" => c.on_focused_monitor_changed = ctx.commands(path, v),
            "enable-normalization-flatten-containers" => {
                c.flatten_containers = ctx.bool(path, v).unwrap_or(c.flatten_containers)
            }
            "enable-normalization-opposite-orientation-for-nested-containers" => {
                c.opposite_orientation = ctx.bool(path, v).unwrap_or(c.opposite_orientation)
            }
            "default-root-container-layout" => match ctx.string(path, v) {
                Some("tiles" | "list") => c.default_layout = Layout::Tiles,
                Some("accordion") => c.default_layout = Layout::Accordion,
                Some(it) => ctx.error(path, format!("Can't parse layout '{it}'")),
                None => {}
            },
            "default-root-container-orientation" => match ctx.string(path, v) {
                Some("horizontal") => c.default_orientation = Some(Orientation::H),
                Some("vertical") => c.default_orientation = Some(Orientation::V),
                Some("auto") => c.default_orientation = None,
                Some(it) => ctx.error(path, format!("Can't parse default container orientation '{it}'")),
                None => {}
            },
            "adapt-layout-to-monitor-orientation" => c.adapt_layout = ctx.bool(path, v).unwrap_or(c.adapt_layout),
            "start-at-login" => c.start_at_login = ctx.bool(path, v).unwrap_or(c.start_at_login),
            "auto-reload-config" => c.auto_reload = ctx.bool(path, v).unwrap_or(c.auto_reload),
            // There are no hidden apps on Windows
            "automatically-unhide-macos-hidden-apps" => _ = ctx.bool(path, v),
            "show-empty-workspaces-in-menu" => {
                c.show_empty_workspaces_in_menu = ctx.bool(path, v).unwrap_or(c.show_empty_workspaces_in_menu)
            }
            "accordion-padding" => c.accordion_padding = ctx.int(path, v).unwrap_or(c.accordion_padding),
            "persistent-workspaces" => {
                let names = ctx.strings(path, v).unwrap_or_default();
                let unique: std::collections::HashSet<_> = names.iter().collect();
                if unique.len() == names.len() {
                    c.persistent_workspaces = names;
                } else {
                    ctx.error(path, "Contains duplicated workspace names");
                }
            }
            "exec-on-workspace-change" => c.exec_on_workspace_change = ctx.strings(path, v).unwrap_or_default(),
            "exec" => c.exec_env = ctx.exec(path, v).unwrap_or(c.exec_env),
            "gaps" => c.gaps = ctx.gaps(path, v),
            "focus-follows-mouse" => {
                for (key, v) in ctx.table(path, v).into_iter().flatten() {
                    let path = sub(path, key);
                    match key.as_str() {
                        "enabled" => c.focus_follows_mouse = ctx.bool(&path, v).unwrap_or(false),
                        _ => ctx.unknown_key(&path),
                    }
                }
            }
            "workspace-to-monitor-force-assignment" => c.force_assignment = ctx.force_assignment(path, v),
            "on-window-detected" => c.on_window_detected = ctx.window_detected(path, v),
            "non-empty-workspaces-root-containers-layout-on-startup" => {
                if ctx.string(path, v).is_some_and(|x| x != "smart") {
                    ctx.error(path, format!("'{path}' is deprecated. Please drop it from your config"));
                }
            }
            "indent-for-nested-containers-with-the-same-orientation" => {
                ctx.error(path, "Deprecated. Please drop it from the config. See https://github.com/nikitabobko/AeroSpace/issues/96")
            }
            _ => ctx.unknown_key(path),
        }
    }

    let keys = match root.get("key-mapping") {
        Some(v) => ctx.key_mapping("key-mapping", v),
        None => preset_map(Preset::Qwerty),
    };
    if let Some(v) = root.get("mode") {
        c.modes = ctx.modes("mode", v, &keys);
    }

    let commands = || c.modes.values().flat_map(|x| x.values()).flat_map(|x| x.commands.flatten());
    if version == 1 {
        if root.contains_key("persistent-workspaces") {
            ctx.error("persistent-workspaces", "This config option is only available since 'config-version = 2'");
        }
        let mut names: Vec<String> = Vec::new();
        let bound = commands().filter_map(|x| match &x.cmd {
            Cmd::Workspace { target: WorkspaceTarget::Direct(it), .. } => Some(it),
            Cmd::MoveNodeToWorkspace { target: WorkspaceTarget::Direct(it), .. } => Some(it),
            _ => None,
        });
        for name in bound.chain(c.force_assignment.keys()) {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        c.persistent_workspaces = names;
    }
    if c.flatten_containers && c.modes.values().flat_map(|x| x.values()).flat_map(|x| x.commands.flatten()).any(|x| matches!(x.cmd, Cmd::Split(_))) {
        ctx.error(
            "",
            "The config contains:\n\
             1. usage of 'split' command\n\
             2. enable-normalization-flatten-containers = true\n\
             These two settings don't play nicely together. 'split' command has no effect when enable-normalization-flatten-containers is disabled.\n\n\
             My recommendation: keep the normalizations enabled, and prefer 'join-with' over 'split'.",
        );
    }
    let mut warnings = Vec::new();
    if version < 2 {
        warnings.push(format!(
            "[WARNING] The current 'config-version = {version}' is outdated. \
             Please consider migrating to 'config-version = 2'. \
             See https://nikitabobko.github.io/AeroSpace/guide#config-version for the migration guide."
        ));
    }
    ParsedConfig { config: c, errors: ctx.errors, warnings, fatal: false }
}

/// Ported from ConfigTest.swift
#[cfg(test)]
mod tests {
    use super::*;

    fn errors(raw: &str) -> Vec<String> {
        parse_config(raw).errors
    }

    #[test]
    fn example_configs() {
        for raw in [DEFAULT_CONFIG, include_str!("../../docs/config-examples/default-config.toml"), include_str!("../../docs/config-examples/i3-like-config-example.toml")] {
            let result = parse_config(raw);
            assert_eq!((result.errors, result.warnings), (vec![], vec![]));
        }
        assert_eq!(Config::built_in().modes.len(), 2);
    }

    #[test]
    fn config_version() {
        let result = parse_config("");
        assert!(result.errors.is_empty() && !result.fatal);
        assert!(result.warnings[0].starts_with("[WARNING] The current 'config-version = 1' is outdated."));
        assert_eq!(errors("config-version = 0"), ["[ERROR] config-version: config-version must be in [1, 2] range"]);
    }

    #[test]
    fn diagnostics() {
        for (raw, expected) in [
            ("exec-on-workspace-change = ['', 1]", "exec-on-workspace-change[1]: Expected type is 'String'. But actual type is 'Int'"),
            ("config-version = 2\npersistent-workspaces = ['a', 'a']", "persistent-workspaces: Contains duplicated workspace names"),
            ("persistent-workspaces = ['a']", "persistent-workspaces: This config option is only available since 'config-version = 2'"),
            ("mode.main.binding.alt-a = [1, 'focus right']", "mode.main.binding.alt-a[0]: Expected type is 'String'. But actual type is 'Int'"),
            ("mode.foo.binding.alt-h = 'focus left'", "mode: Please specify 'main' mode"),
            ("mode.main.binding.aalt-j = 'focus down'", "mode.main.binding.aalt-j: Can't parse modifiers in 'aalt-j' binding"),
            ("mode.main.binding.alt-hh = 'focus down'", "mode.main.binding.alt-hh: Can't parse the key in 'alt-hh' binding"),
            ("unknownKey = true", "unknownKey: Unknown top-level key"),
            ("gaps.unknownKey = true", "gaps.unknownKey: Unknown key"),
            ("foo = 1.0", "foo: Unsupported TOML type: Double"),
            ("on-focus-changed = 1", "on-focus-changed: Expected types are 'string' or 'array'. But actual type is 'int'"),
            ("gaps.inner.horizontal = [true]", "gaps.inner.horizontal: The last item in the array must be of type Int"),
            ("gaps.inner.vertical = [{ foo.main = 1 }, 1]", "gaps.inner.vertical[0]: The table is expected to have a single key 'monitor'"),
            ("gaps.inner.vertical = [{ monitor = { foo = 2, bar = 3 } }, 1]", "gaps.inner.vertical[0].monitor: The table is expected to have a single key"),
            ("key-mapping.key-notation-to-key-code.q = 'qw'", "key-mapping.key-notation-to-key-code.q: 'qw' is invalid key code"),
            ("on-window-detected = [{ if = 'true' }]", "on-window-detected[0]: 'run' is mandatory key"),
            ("workspace-to-monitor-force-assignment.w = 0", "workspace-to-monitor-force-assignment.w: Monitor sequence numbers uses 1-based indexing. Values less than 1 are illegal"),
        ] {
            assert_eq!(errors(raw), [format!("[ERROR] {expected}")], "{raw}");
        }
        let split = errors("[mode.main.binding]\nalt-s = 'split horizontal'");
        assert!(split[0].starts_with("[ERROR] The config contains:\n1. usage of 'split' command\n2. enable"), "{split:?}");
    }

    #[test]
    fn syntax_errors_prevent_reload() {
        for (raw, line) in [("true", 1), ("\n1", 2), ("foo: 1", 1), ("a = ", 1), ("a = 1\nb = \nc = 2", 2)] {
            let result = parse_config(raw);
            assert!(result.fatal);
            assert!(result.errors[0].starts_with(&format!("[ERROR] (Line {line}) Syntax error: ")), "{:?}", result.errors);
        }
    }

    #[test]
    fn bindings_and_version_1_persistent_workspaces() {
        let result = parse_config(
            "[key-mapping.key-notation-to-key-code]\nunicorn = 'u'\n[mode.main.binding]\n\
             shift-alt-unicorn = 'workspace 1'\nwin-b = ['workspace 2', 'focus left']",
        );
        assert_eq!(result.errors, [""; 0]);
        assert_eq!(result.config.persistent_workspaces, ["1", "2"]);
        let ids: Vec<_> = result.config.modes["main"].keys().cloned().collect();
        assert_eq!(ids, ["alt-shift-u", "cmd-b"]);
        assert_eq!(result.config.modes["main"]["alt-shift-u"].notation, "shift-alt-unicorn");
    }

    #[test]
    fn window_detected_callbacks() {
        let result = parse_config(
            "on-window-detected = [
                { # 0
                    if = 'true',
                    check-further-callbacks = true,
                    run = ['layout floating', 'move-node-to-workspace W'],
                },
                { if.app-id = 'a.exe', run = [], }, # 1
                {}, # 2
                { if = '', run = ''}, # 3
                { check-further-callbacks = true, run = '', }, # 4
            ]",
        );
        assert_eq!(result.config.on_window_detected.len(), 3);
        assert_eq!(result.errors.len(), 3);
        assert!(result.errors[0].starts_with("[ERROR] on-window-detected[2]: Omitting 'if' is error prone."));
        assert!(result.errors[2].starts_with("[ERROR] on-window-detected[3]: Omitting 'if' is error prone."));
    }

    #[test]
    fn gaps_per_monitor() {
        let result = parse_config("gaps.outer.right = [{ monitor.2 = 7 }, { monitor.\"built-in\" = 3 }, 8]");
        let expected = vec![
            (MonitorDescription::SequenceNumber(2), 7),
            (MonitorDescription::Pattern(Regex::new("built-in").unwrap()), 3),
        ];
        assert_eq!(result.errors, [""; 0]);
        assert_eq!(result.config.gaps.right, Dynamic::PerMonitor(expected, 8));
    }

    #[test]
    fn exec_env() {
        let env = parse_config("[exec.env-vars]\nPath = 'foo;${PATH}'\nA = '${INHERITED}!'").config.exec_env;
        assert_eq!(env["Path"], "foo;TEST_PATH");
        assert_eq!(env["A"], "inherited!");
        assert!(!env.contains_key("PATH"));
        assert_eq!(errors("exec.env-vars.A = '${B}'").len(), 1);
    }
}
