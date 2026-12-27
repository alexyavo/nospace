//! Command line of every command. The flags, the restrictions and the error texts match Sources/Common/cmdArgs

use crate::help::help;
use crate::util::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    /// The first element is the subcommand
    pub raw: Vec<String>,
    pub window_id: Option<u32>,
    pub workspace: Option<String>,
    /// --stdin or --no-stdin
    pub stdin: Option<bool>,
    pub cmd: Cmd,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NextPrev {
    Next,
    Prev,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DirOrDfs {
    Dir(Direction),
    Dfs(NextPrev),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FocusTarget {
    Dir(Direction),
    Dfs(NextPrev),
    WindowId(u32),
    DfsIndex(u32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FocusEdge {
    Stop,
    Fail,
    WrapWorkspace,
    WrapAllMonitors,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MoveEdge {
    Stop,
    Fail,
    CreateImplicitContainer,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MonitorTarget {
    Dir(Direction),
    Relative(NextPrev),
    Patterns(Vec<MonitorDescription>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum MonitorDescription {
    /// 1-based
    SequenceNumber(usize),
    Main,
    Secondary,
    Pattern(Regex),
}

#[derive(Clone, Debug, PartialEq)]
pub enum WorkspaceTarget {
    Relative(NextPrev),
    Direct(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Toggle {
    On,
    Off,
    Toggle,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LayoutDescription {
    Accordion,
    Tiles,
    Horizontal,
    Vertical,
    HAccordion,
    VAccordion,
    HTiles,
    VTiles,
    Tiling,
    Floating,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MonitorId {
    Focused,
    All,
    Mouse,
    /// 0-based
    Index(i64),
}

#[derive(Clone, Debug, PartialEq)]
pub enum WorkspaceFilter {
    Focused,
    Visible,
    Name(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MouseTarget {
    MonitorLazy,
    MonitorForce,
    WindowLazy,
    WindowForce,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dimension {
    Width,
    Height,
    Smart,
    SmartOpposite,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Units {
    Set(u32),
    Add(u32),
    Subtract(u32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Callback {
    WindowDetected,
    FocusChanged,
    FocusedMonitorChanged,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SplitArg {
    Horizontal,
    Vertical,
    Opposite,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VolumeAction {
    Up,
    Down,
    MuteToggle,
    MuteOn,
    MuteOff,
    Set(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EventType {
    FocusChanged,
    FocusedMonitorChanged,
    WorkspaceChanged,
    ModeChanged,
    WindowDetected,
    BindingTriggered,
}

impl LayoutDescription {
    pub fn name(self) -> &'static str {
        LAYOUTS.iter().find(|x| x.1 == self).unwrap().0
    }
}

impl EventType {
    pub const ALL: &'static [(&'static str, EventType)] = &[
        ("focus-changed", EventType::FocusChanged),
        ("focused-monitor-changed", EventType::FocusedMonitorChanged),
        ("focused-workspace-changed", EventType::WorkspaceChanged),
        ("mode-changed", EventType::ModeChanged),
        ("window-detected", EventType::WindowDetected),
        ("binding-triggered", EventType::BindingTriggered),
    ];
    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|x| x.1 == self).unwrap().0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ConfigMode {
    Get(String),
    MajorKeys,
    AllKeys,
    ConfigPath,
}

/// How list-* commands print
#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub format: Format,
    pub count: bool,
    pub json: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowFilter {
    pub monitors: Vec<MonitorId>,
    pub focused: bool,
    pub workspaces: Vec<WorkspaceFilter>,
    pub pid: Option<i32>,
    pub app_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    BalanceSizes,
    Close { quit_if_last: bool },
    CloseAllButCurrent { quit_if_last: bool },
    Config { mode: ConfigMode, json: bool, keys: bool },
    DebugWindows,
    Echo { args: Vec<Format>, stderr: bool },
    Enable { state: Toggle, fail_if_noop: bool },
    Eval { expr: String },
    ExecAndForget { script: String, new_window_app: Option<String> },
    True,
    False,
    Flatten,
    Focus {
        target: FocusTarget,
        all_monitors: bool,
        edge: FocusEdge,
        fail_if_fullscreen: bool,
        fail_if_native_fullscreen: bool,
        floating_as_tiling: bool,
    },
    FocusBackAndForth,
    FocusMonitor { target: MonitorTarget, wrap: bool },
    Fullscreen { toggle: Toggle, no_outer_gaps: bool, fail_if_noop: bool },
    JoinWith(Direction),
    Layout { toggle_between: Vec<LayoutDescription>, root: bool, fail_if_noop: bool, for_next_detected: bool },
    ListApps { hidden: Option<bool>, output: Output },
    ListExecEnvVars,
    ListModes { current: bool, count: bool, json: bool },
    ListMonitors { focused: Option<bool>, mouse: Option<bool>, output: Output },
    ListWindows { filter: WindowFilter, output: Output },
    ListWorkspaces { monitors: Vec<MonitorId>, visible: Option<bool>, empty: Option<bool>, output: Output },
    NativeFullscreen { toggle: Toggle, fail_if_noop: bool },
    NativeMinimize,
    Mode(String),
    Move {
        direction: Direction,
        all_monitors: bool,
        edge: MoveEdge,
        fail_if_fullscreen: bool,
        fail_if_native_fullscreen: bool,
    },
    MoveMouse { target: MouseTarget, fail_if_noop: bool },
    MoveNodeToMonitor { target: MonitorTarget, wrap: bool, focus_follows: bool, fail_if_noop: bool },
    MoveNodeToWorkspace { target: WorkspaceTarget, wrap: bool, focus_follows: bool, fail_if_noop: bool },
    MoveWindowsToWorkspace { target: String, focus_follows: bool, fail_if_noop: bool },
    MoveWorkspaceToMonitor { target: MonitorTarget, wrap: bool },
    ReloadConfig { no_gui: bool, dry_run: bool, warnings_as_errors: bool },
    Resize { dimension: Dimension, units: Units },
    RunCallback { callback: Callback, every_window: bool },
    Split(SplitArg),
    Subscribe { events: Vec<EventType>, send_initial: bool },
    SummonWorkspace { target: String, fail_if_noop: bool },
    Swap { target: DirOrDfs, swap_focus: bool, wrap: bool },
    Test { not: bool, lhs: Var, regex: bool, rhs: String },
    TriggerBinding { mode: String, binding: String },
    Volume { action: VolumeAction, gui: bool },
    Workspace { target: WorkspaceTarget, auto_back_and_forth: bool, cycle_windows: bool, wrap: bool, fail_if_noop: bool },
    WorkspaceBackAndForth,
}

impl Command {
    pub fn describe(&self) -> String {
        match &self.cmd {
            Cmd::ExecAndForget { script, new_window_app: Some(app) } => format!("exec-and-forget --new-window {app} {script}"),
            Cmd::ExecAndForget { script, .. } => format!("exec-and-forget {script}"),
            _ => join_args(&self.raw),
        }
    }

    /// Commands that change the layout make the remembered layout of just closed windows obsolete
    pub fn resets_closed_windows_cache(&self) -> bool {
        matches!(
            self.cmd,
            Cmd::Move { .. }
                | Cmd::JoinWith(_)
                | Cmd::Swap { .. }
                | Cmd::Resize { .. }
                | Cmd::Split(_)
                | Cmd::Flatten
                | Cmd::Layout { .. }
                | Cmd::MoveNodeToMonitor { .. }
                | Cmd::MoveNodeToWorkspace { .. }
                | Cmd::MoveWindowsToWorkspace { .. }
                | Cmd::MoveWorkspaceToMonitor { .. }
                | Cmd::SummonWorkspace { .. }
                | Cmd::Eval { .. }
                | Cmd::RunCallback { .. }
        )
    }
}

// ---- Interpolation variables

/// Name of an interpolation variable. Always one of the constants below
pub type Var = &'static str;

#[derive(Clone, Debug, PartialEq)]
pub enum FormatToken {
    Literal(String),
    Var(Var),
}

pub type Format = Vec<FormatToken>;

pub const WINDOW_VARS: &[Var] =
    &["window-id", "window-is-fullscreen", "window-title", "window-layout", "window-parent-container-layout"];
pub const WORKSPACE_VARS: &[Var] =
    &["workspace", "workspace-is-focused", "workspace-is-visible", "workspace-root-container-layout"];
pub const APP_VARS: &[Var] = &["app-bundle-id", "app-name", "app-pid", "app-exec-path", "app-bundle-path"];
pub const MONITOR_VARS: &[Var] = &["monitor-id", "monitor-appkit-nsscreen-screens-id", "monitor-name", "monitor-is-main"];
pub const PLAIN_VARS: &[Var] = &["right-padding", "newline", "tab"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ObjKind {
    Window,
    Workspace,
    App,
    Monitor,
}

pub fn available_vars(kind: ObjKind) -> Vec<Var> {
    let lists: &[&[Var]] = match kind {
        ObjKind::App => &[APP_VARS, PLAIN_VARS],
        ObjKind::Monitor => &[MONITOR_VARS, PLAIN_VARS],
        ObjKind::Workspace => &[WORKSPACE_VARS, MONITOR_VARS, PLAIN_VARS],
        ObjKind::Window => &[WINDOW_VARS, WORKSPACE_VARS, MONITOR_VARS, APP_VARS, PLAIN_VARS],
    };
    lists.concat()
}

fn parse_format(s: &str, allow_plain: bool) -> Res<Format> {
    let mut vars = [WINDOW_VARS, WORKSPACE_VARS, APP_VARS, MONITOR_VARS].concat();
    if allow_plain {
        vars.extend(PLAIN_VARS);
    }
    let parse = |token| match token {
        RawToken::Literal(it) => Ok(FormatToken::Literal(it)),
        RawToken::Var(name) => match vars.iter().find(|x| **x == name) {
            Some(var) => Ok(FormatToken::Var(var)),
            None => Err(format!("Can't parse '{name}'.\nPossible values: {}", union(&vars))),
        },
    };
    interpolation_tokens(s, '%')?.into_iter().map(parse).collect()
}

fn json_format_error(format: &Format) -> Option<&'static str> {
    format.iter().find_map(|x| match x {
        FormatToken::Var("right-padding") => {
            Some("%{right-padding} interpolation variable is not allowed when --json is used")
        }
        FormatToken::Literal(it) if it.chars().any(|c| c != ' ') => {
            Some("Only interpolation variables and spaces are allowed in '--format' when '--json' is used")
        }
        _ => None,
    })
}

// ---- Values

fn union<S: AsRef<str>>(values: &[S]) -> String {
    format!("({})", values.iter().map(|x| x.as_ref()).collect::<Vec<_>>().join("|"))
}

fn names<T>(table: &[(&'static str, T)]) -> Vec<&'static str> {
    table.iter().map(|x| x.0).collect()
}

pub fn parse_enum<T: Clone>(s: &str, table: &[(&'static str, T)]) -> Res<T> {
    let found = table.iter().find(|x| x.0 == s).map(|x| x.1.clone());
    found.ok_or_else(|| format!("Can't parse '{s}'.\nPossible values: {}", union(&names(table))))
}

pub fn parse_workspace_name(s: &str) -> Res<String> {
    const RESERVED: &[&str] = &[
        "focused", "non-focused", "visible", "invisible", "non-visible", "active", "non-active", "inactive", "back-and-forth",
        "back_and_forth", "previous", "prev", "next", "monitor", "workspace", "monitors", "workspaces", "all", "none", "mouse",
        "target",
    ];
    Err(if RESERVED.contains(&s) {
        format!("'{s}' is a reserved workspace name")
    } else if s.is_empty() {
        "Empty workspace name is forbidden".into()
    } else if s.contains(',') {
        "Workspace names are not allowed to contain comma".into()
    } else if s.starts_with('_') {
        "Workspace names starting with underscore are reserved for future use".into()
    } else if s.starts_with('-') {
        "Workspace names starting with dash are disallowed".into()
    } else if s.contains(char::is_whitespace) {
        "Whitespace characters are forbidden in workspace names".into()
    } else {
        return Ok(s.into());
    })
}

pub fn parse_monitor_description(s: &str) -> Res<MonitorDescription> {
    if let Ok(int) = s.parse::<i64>() {
        return if int >= 1 {
            Ok(MonitorDescription::SequenceNumber(int as usize))
        } else {
            Err("Monitor sequence numbers uses 1-based indexing. Values less than 1 are illegal".into())
        };
    }
    match s {
        "main" => Ok(MonitorDescription::Main),
        "secondary" => Ok(MonitorDescription::Secondary),
        "" => Err("Empty string is an illegal monitor description".into()),
        _ => Regex::new(s).map(MonitorDescription::Pattern),
    }
}

const DIRECTIONS: &[(&str, Direction)] =
    &[("left", Direction::Left), ("down", Direction::Down), ("up", Direction::Up), ("right", Direction::Right)];
const DIRECTIONS_OR_DFS: &[(&str, DirOrDfs)] = &[
    ("left", DirOrDfs::Dir(Direction::Left)),
    ("down", DirOrDfs::Dir(Direction::Down)),
    ("up", DirOrDfs::Dir(Direction::Up)),
    ("right", DirOrDfs::Dir(Direction::Right)),
    ("dfs-next", DirOrDfs::Dfs(NextPrev::Next)),
    ("dfs-prev", DirOrDfs::Dfs(NextPrev::Prev)),
];
const BOUNDARIES: &[(&str, bool)] = &[("workspace", false), ("all-monitors-outer-frame", true)];
const FOCUS_EDGES: &[(&str, FocusEdge)] = &[
    ("stop", FocusEdge::Stop),
    ("fail", FocusEdge::Fail),
    ("wrap-around-the-workspace", FocusEdge::WrapWorkspace),
    ("wrap-around-all-monitors", FocusEdge::WrapAllMonitors),
];
const MOVE_EDGES: &[(&str, MoveEdge)] = &[
    ("stop", MoveEdge::Stop),
    ("fail", MoveEdge::Fail),
    ("create-implicit-container", MoveEdge::CreateImplicitContainer),
];
const LAYOUTS: &[(&str, LayoutDescription)] = &[
    ("accordion", LayoutDescription::Accordion),
    ("tiles", LayoutDescription::Tiles),
    ("horizontal", LayoutDescription::Horizontal),
    ("vertical", LayoutDescription::Vertical),
    ("h_accordion", LayoutDescription::HAccordion),
    ("v_accordion", LayoutDescription::VAccordion),
    ("h_tiles", LayoutDescription::HTiles),
    ("v_tiles", LayoutDescription::VTiles),
    ("tiling", LayoutDescription::Tiling),
    ("floating", LayoutDescription::Floating),
];
const TOGGLES: &[(&str, Toggle)] = &[("on", Toggle::On), ("off", Toggle::Off), ("toggle", Toggle::Toggle)];
const MOUSE_TARGETS: &[(&str, MouseTarget)] = &[
    ("monitor-lazy-center", MouseTarget::MonitorLazy),
    ("monitor-force-center", MouseTarget::MonitorForce),
    ("window-lazy-center", MouseTarget::WindowLazy),
    ("window-force-center", MouseTarget::WindowForce),
];
const DIMENSIONS: &[(&str, Dimension)] = &[
    ("width", Dimension::Width),
    ("height", Dimension::Height),
    ("smart", Dimension::Smart),
    ("smart-opposite", Dimension::SmartOpposite),
];
const CALLBACKS: &[(&str, Callback)] = &[
    ("on-window-detected", Callback::WindowDetected),
    ("on-focus-changed", Callback::FocusChanged),
    ("on-focused-monitor-changed", Callback::FocusedMonitorChanged),
];
const SPLITS: &[(&str, SplitArg)] =
    &[("horizontal", SplitArg::Horizontal), ("vertical", SplitArg::Vertical), ("opposite", SplitArg::Opposite)];
const VOLUME_UNION: &str = "(up|down|mute-toggle|mute-on|mute-off|set)";
const MONITOR_TARGET: &str = "(left|down|up|right|next|prev|<monitor-pattern>)";
const WORKSPACE_TARGET: &str = "(<workspace-name>|next|prev)";

// ---- Parser

fn is_flag(s: &str) -> bool {
    s.starts_with('-') && s != "-" && s != "--"
}

/// A flag of a command
#[derive(Clone, Copy)]
enum Flag {
    Switch,
    /// "--empty" or "--empty no"
    YesNo,
    /// The value is placeholder
    Value(&'static str),
    /// The value is checked against a table later. The value is the error message if it's missing
    Enum(&'static str),
    /// All arguments up to the next flag
    List,
    Format(ObjKind),
}

struct Input<'a> {
    args: &'a [String],
    index: usize,
    saw_dash_dash: bool,
}

impl Input<'_> {
    fn arg(&self) -> &str {
        &self.args[self.index]
    }
    fn next_value(&mut self) -> Option<String> {
        let arg = self.args.get(self.index).filter(|x| !is_flag(x))?;
        self.index += 1;
        Some(arg.clone())
    }
    /// The arguments up to the next flag. Doesn't advance
    fn values(&self) -> Vec<String> {
        self.args[self.index..].iter().take_while(|x| !is_flag(x)).cloned().collect()
    }
}

struct Parser<'a> {
    input: Input<'a>,
    flags: &'a [(&'static str, Flag)],
    errors: Vec<String>,
    seen: Vec<(&'static str, Vec<String>)>,
    is_resize: bool,
    aborted: bool,
    help: bool,
}

type Positional<'a> = (&'static str, bool, Box<dyn FnMut(&mut Input) -> Res<()> + 'a>);

impl Parser<'_> {
    fn has(&self, flag: &str) -> bool {
        self.seen.iter().any(|x| x.0 == flag)
    }
    fn values(&self, flag: &str) -> &[String] {
        self.seen.iter().rev().find(|x| x.0 == flag).map_or(&[], |x| &x.1)
    }
    fn value(&self, flag: &str) -> Option<&String> {
        self.values(flag).first()
    }
    fn yes_no(&self, flag: &str) -> Option<bool> {
        self.has(flag).then(|| self.value(flag).is_none())
    }
    fn parsed<T>(&mut self, flag: &str, parse: impl Fn(&str) -> Res<T>) -> Option<T> {
        match parse(self.value(flag)?) {
            Ok(it) => Some(it),
            Err(e) => {
                self.errors.push(e);
                None
            }
        }
    }
    fn wrapped<T>(&mut self, flag: &str, parse: impl Fn(&str) -> Res<T>) -> Option<T> {
        self.parsed(flag, |s| parse(s).map_err(|e| format!("Failed to parse '{s}' CLI argument: {e}")))
    }

    fn run(&mut self, mut positional: Vec<Positional>) {
        let mut position = 0;
        while !self.aborted && self.input.index < self.input.args.len() {
            let arg = self.input.arg().to_string();
            if !self.input.saw_dash_dash && (arg == "-h" || arg == "--help") {
                self.help = true;
                return;
            }
            let negative_number = self.is_resize && arg.strip_prefix('-').is_some_and(|x| x.starts_with(|c: char| c.is_ascii_digit()));
            if !self.input.saw_dash_dash && is_flag(&arg) && !negative_number {
                self.flag(&arg);
                continue;
            }
            if arg == "--" {
                self.input.saw_dash_dash = true;
            }
            match positional.get_mut(position) {
                Some((_, _, parse)) => {
                    if let Err(e) = parse(&mut self.input) {
                        self.errors.push(e);
                    }
                    position += 1;
                }
                None => {
                    self.errors.push(format!("Unknown argument '{arg}'"));
                    self.aborted = true;
                }
            }
        }
        for (placeholder, mandatory, _) in positional.iter().skip(position) {
            if *mandatory {
                self.errors.push(format!("Argument '{placeholder}' is mandatory"));
            }
        }
    }

    fn flag(&mut self, arg: &str) {
        let Some(&(name, flag)) = self.flags.iter().find(|x| x.0 == arg) else {
            self.errors.push(format!("Unknown flag '{arg}'"));
            self.aborted = true;
            return;
        };
        self.input.index += 1;
        if self.has(name) {
            self.errors.push(format!("Duplicated option '{arg}'"));
        }
        let mut required = |input: &mut Input, error: String| match input.next_value() {
            Some(it) => vec![it],
            None => {
                self.errors.push(error);
                vec![]
            }
        };
        let values = match flag {
            Flag::Switch => vec![],
            Flag::YesNo => {
                let no = self.input.args.get(self.input.index).filter(|x| *x == "no").cloned();
                self.input.index += no.is_some() as usize;
                no.into_iter().collect()
            }
            Flag::Value(placeholder) => required(&mut self.input, format!("'{arg}' must be followed by '{placeholder}'")),
            Flag::Enum(error) => required(&mut self.input, error.into()),
            Flag::Format(kind) => {
                let vars = prefix_lines(&available_vars(kind).join("\n"), "  ");
                required(&mut self.input, format!("<output-format> is mandatory. Possible values:\n{vars}"))
            }
            Flag::List => {
                let values = self.input.values();
                self.input.index += values.len();
                values
            }
        };
        self.seen.push((name, values));
    }

    fn conflicts(&mut self, conflicts: &[&[&str]]) {
        for conflict in conflicts {
            let mut found: Vec<_> = conflict.iter().copied().filter(|x| self.has(x)).collect();
            if found.len() > 1 {
                found.sort();
                self.errors.push(format!("Conflicting options: {}", found.join(", ")));
                break;
            }
        }
    }

    fn format(&mut self, default: &str) -> Format {
        let parse = |s: &str| parse_format(s, true).map_err(|e| format!("Failed to parse <output-format>. {e}"));
        let format = self.parsed("--format", parse).unwrap_or_default();
        if format.is_empty() { parse_format(default, true).unwrap() } else { format }
    }

    fn output(&mut self, default: &str) -> Output {
        Output { format: self.format(default), count: self.has("--count"), json: self.has("--json") }
    }

    fn monitors(&mut self) -> Vec<MonitorId> {
        const POSSIBLE: &str = "<monitor> possible values: (<monitor-id>|focused|mouse|all)";
        if !self.has("--monitor") {
            return vec![];
        }
        let parse = |s: &String| match s.as_str() {
            "mouse" => Ok(MonitorId::Mouse),
            "all" => Ok(MonitorId::All),
            "focused" => Ok(MonitorId::Focused),
            _ => match s.parse::<i64>() {
                Ok(it) => Ok(MonitorId::Index(it - 1)),
                Err(_) => Err(format!("Can't parse monitor ID '{s}'. {POSSIBLE}")),
            },
        };
        let result: Res<Vec<_>> = self.values("--monitor").iter().map(parse).collect();
        match result {
            Ok(it) if !it.is_empty() => return it,
            Ok(_) => self.errors.push(format!("<monitor>... is mandatory. {POSSIBLE}")),
            Err(e) => self.errors.push(e),
        }
        vec![]
    }

    fn workspaces(&mut self) -> Vec<WorkspaceFilter> {
        if !self.has("--workspace") {
            return vec![];
        }
        let parse = |s: &String| match s.as_str() {
            "visible" => Ok(WorkspaceFilter::Visible),
            "focused" => Ok(WorkspaceFilter::Focused),
            _ => parse_workspace_name(s).map(WorkspaceFilter::Name),
        };
        let result: Res<Vec<_>> = self.values("--workspace").iter().map(parse).collect();
        match result {
            Ok(it) if !it.is_empty() => return it,
            Ok(_) => self.errors.push(
                "<workspace>... is mandatory. <workspace> possible values: (<workspace-name>|focused|visible)".into(),
            ),
            Err(e) => self.errors.push(e),
        }
        vec![]
    }
}

pub enum ParseError {
    Help(String),
    Failure(String),
}

pub type Parsed<T> = Result<T, ParseError>;

impl ParseError {
    pub fn message(self) -> String {
        match self {
            ParseError::Help(s) | ParseError::Failure(s) => s,
        }
    }
}

impl From<String> for ParseError {
    fn from(s: String) -> Self {
        ParseError::Failure(s)
    }
}

/// Fails with the message if the condition is true
fn deny(condition: bool, message: &str) -> Result<(), ParseError> {
    if condition { Err(ParseError::Failure(message.into())) } else { Ok(()) }
}

fn mandatory<'a, T>(
    slot: &'a mut Option<T>,
    placeholder: &'static str,
    parse: impl Fn(&str) -> Res<T> + 'a,
) -> Positional<'a> {
    custom(slot, placeholder, move |input| {
        input.index += 1;
        parse(&input.args[input.index - 1])
    })
}

fn custom<'a, T>(
    slot: &'a mut Option<T>,
    placeholder: &'static str,
    parse: impl Fn(&mut Input) -> Res<T> + 'a,
) -> Positional<'a> {
    let parse = move |input: &mut Input| {
        *slot = Some(parse(input)?);
        Ok(())
    };
    (placeholder, true, Box::new(parse))
}

fn optional(mut it: Positional) -> Positional {
    it.1 = false;
    it
}

fn dash_dash<'a>(mandatory: bool) -> Positional<'a> {
    let parse = move |input: &mut Input| {
        if input.arg() == "--" {
            input.index += 1;
        } else if mandatory {
            return Err(format!("Expected: --. Got: '{}'", input.arg()));
        }
        Ok(())
    };
    ("--", mandatory, Box::new(parse))
}

fn monitor_target(input: &mut Input) -> Res<MonitorTarget> {
    if !input.saw_dash_dash {
        let arg = input.arg();
        let target = match arg {
            "next" => Some(MonitorTarget::Relative(NextPrev::Next)),
            "prev" => Some(MonitorTarget::Relative(NextPrev::Prev)),
            _ => Direction::parse(arg).map(MonitorTarget::Dir),
        };
        if let Some(target) = target {
            input.index += 1;
            return Ok(target);
        }
    }
    let values = input.values();
    input.index += values.len().max(1);
    values.iter().map(|x| parse_monitor_description(x)).collect::<Res<_>>().map(MonitorTarget::Patterns)
}

fn workspace_target(input: &mut Input) -> Res<WorkspaceTarget> {
    input.index += 1;
    match input.args[input.index - 1].as_str() {
        "next" if !input.saw_dash_dash => Ok(WorkspaceTarget::Relative(NextPrev::Next)),
        "prev" if !input.saw_dash_dash => Ok(WorkspaceTarget::Relative(NextPrev::Prev)),
        name => parse_workspace_name(name).map(WorkspaceTarget::Direct),
    }
}

fn layouts(input: &mut Input) -> Res<Vec<LayoutDescription>> {
    let values = input.values();
    input.index += values.len().max(1);
    let parse = |s: &String| match s.as_str() {
        "list" => Ok(LayoutDescription::Tiles),
        "h_list" => Ok(LayoutDescription::HTiles),
        "v_list" => Ok(LayoutDescription::VTiles),
        _ => {
            let found = LAYOUTS.iter().find(|x| x.0 == s).map(|x| x.1);
            found.ok_or_else(|| format!("Can't parse '{s}'\nPossible values: {}", union(&names(LAYOUTS))))
        }
    };
    values.iter().map(parse).collect()
}

fn events(input: &mut Input) -> Res<Vec<EventType>> {
    let values = input.values();
    input.index += values.len().max(1);
    let mut result = Vec::new();
    for value in &values {
        let event = parse_enum(value, EventType::ALL)?;
        if result.contains(&event) {
            return Err(format!("Duplicate event '{value}'"));
        }
        result.push(event);
    }
    Ok(result)
}

fn units(s: &str) -> Res<Units> {
    let (constructor, digits): (fn(u32) -> Units, _) = match s.as_bytes().first() {
        Some(b'+') => (Units::Add, &s[1..]),
        Some(b'-') => (Units::Subtract, &s[1..]),
        _ => (Units::Set, s),
    };
    digits.parse().map(constructor).map_err(|_| "<number> argument must be a number".into())
}

fn volume(input: &mut Input) -> Res<VolumeAction> {
    let arg = input.arg().to_string();
    input.index += 1;
    Ok(match arg.as_str() {
        "up" => VolumeAction::Up,
        "down" => VolumeAction::Down,
        "mute-toggle" => VolumeAction::MuteToggle,
        "mute-on" => VolumeAction::MuteOn,
        "mute-off" => VolumeAction::MuteOff,
        "set" => {
            let value = input.args.get(input.index).ok_or("set argument must be followed by <number>")?.clone();
            input.index += 1;
            let number: i64 = value.parse().map_err(|_| format!("Can't parse number '{value}'"))?;
            if !(0..=100).contains(&number) {
                return Err(format!("{number} must be in range from 0 to 100"));
            }
            VolumeAction::Set(number as u8)
        }
        _ => return Err(format!("Unknown argument '{arg}'. Possible values: {VOLUME_UNION}")),
    })
}

fn on_off(s: &str) -> Res<Toggle> {
    match s {
        "on" => Ok(Toggle::On),
        "off" => Ok(Toggle::Off),
        _ => Err(format!("Can't parse '{s}'. Possible values: on|off")),
    }
}

fn any_string(s: &str) -> Res<String> {
    Ok(s.into())
}

fn parse_u32(s: &str) -> Res<u32> {
    s.parse().map_err(|_| format!("Can't convert '{s}' to UInt32"))
}

const WINDOW_ID: (&str, Flag) = ("--window-id", Flag::Value("<window-id>"));
const WORKSPACE: (&str, Flag) = ("--workspace", Flag::Value("<workspace>"));
const FAIL_IF_NOOP: (&str, Flag) = ("--fail-if-noop", Flag::Switch);
const WRAP_AROUND: (&str, Flag) = ("--wrap-around", Flag::Switch);
const COUNT: (&str, Flag) = ("--count", Flag::Switch);
const JSON: (&str, Flag) = ("--json", Flag::Switch);
const OUTPUT_CONFLICTS: [&[&str]; 2] = [&["--count", "--format"], &["--count", "--json"]];

/// `args` includes the subcommand
pub fn parse_args(args: &[String]) -> Parsed<Command> {
    let Some(name) = args.first().filter(|x| !x.is_empty()) else {
        return Err("Can't parse empty string command".to_string().into());
    };
    let mut tail = args[1..].to_vec();
    let name = match name.as_str() {
        "move-through" => "move",
        "move-workspace-to-display" => "move-workspace-to-monitor",
        "list-windows" => {
            for arg in &mut tail {
                if arg == "--app-id" {
                    *arg = "--app-bundle-id".into();
                }
            }
            "list-windows"
        }
        name => name,
    };
    if name == "exec-and-forget" || help(name).is_empty() {
        return Err(format!("Unrecognized subcommand '{name}'").into());
    }

    let flags: &[(&'static str, Flag)] = match name {
        "balance-sizes" | "flatten-workspace-tree" => &[WORKSPACE],
        "close" => &[("--quit-if-last-window", Flag::Switch), WINDOW_ID],
        "close-all-windows-but-current" => &[("--quit-if-last-window", Flag::Switch)],
        "config" => &[
            JSON,
            ("--keys", Flag::Switch),
            ("--major-keys", Flag::Switch),
            ("--all-keys", Flag::Switch),
            ("--config-path", Flag::Switch),
            ("--get", Flag::Value("<name>")),
        ],
        "debug-windows" | "join-with" | "macos-native-minimize" | "resize" | "split" => &[WINDOW_ID],
        "echo" => &[("--stderr", Flag::Switch), WINDOW_ID],
        "enable" | "move-mouse" | "summon-workspace" => &[FAIL_IF_NOOP],
        "eval" => &[("--stdin", Flag::Switch)],
        "focus" => &[
            ("--ignore-floating", Flag::Switch),
            WINDOW_ID,
            ("--dfs-index", Flag::Value("<dfs-index>")),
            ("--boundaries", Flag::Enum("<boundary> is mandatory")),
            ("--boundaries-action", Flag::Enum("<action> is mandatory")),
            ("--fail-if-fullscreen", Flag::Switch),
            ("--fail-if-macos-native-fullscreen", Flag::Switch),
            WRAP_AROUND,
        ],
        "focus-monitor" => &[WRAP_AROUND],
        "fullscreen" => &[("--no-outer-gaps", Flag::Switch), FAIL_IF_NOOP, WINDOW_ID],
        "layout" => &[
            WINDOW_ID,
            WORKSPACE,
            ("--root", Flag::Switch),
            FAIL_IF_NOOP,
            ("--for-next-detected-window", Flag::Switch),
        ],
        "list-apps" => &[("--macos-native-hidden", Flag::YesNo), ("--format", Flag::Format(ObjKind::App)), COUNT, JSON],
        "list-modes" => &[COUNT, ("--current", Flag::Switch), JSON],
        "list-monitors" => &[
            ("--focused", Flag::YesNo),
            ("--mouse", Flag::YesNo),
            ("--format", Flag::Format(ObjKind::Monitor)),
            COUNT,
            JSON,
        ],
        "list-windows" => &[
            ("--all", Flag::Switch),
            ("--focused", Flag::Switch),
            ("--monitor", Flag::List),
            ("--workspace", Flag::List),
            ("--pid", Flag::Value("<pid>")),
            ("--app-bundle-id", Flag::Value("<app-bundle-id>")),
            ("--format", Flag::Format(ObjKind::Window)),
            COUNT,
            JSON,
        ],
        "list-workspaces" => &[
            ("--focused", Flag::Switch),
            ("--all", Flag::Switch),
            ("--visible", Flag::YesNo),
            ("--empty", Flag::YesNo),
            ("--monitor", Flag::List),
            ("--format", Flag::Format(ObjKind::Workspace)),
            COUNT,
            JSON,
        ],
        "macos-native-fullscreen" => &[FAIL_IF_NOOP, WINDOW_ID],
        "move" => &[
            WINDOW_ID,
            ("--boundaries", Flag::Enum("<boundary> is mandatory")),
            ("--boundaries-action", Flag::Enum("<action> is mandatory")),
            ("--fail-if-fullscreen", Flag::Switch),
            ("--fail-if-macos-native-fullscreen", Flag::Switch),
        ],
        "move-node-to-monitor" => &[WRAP_AROUND, WINDOW_ID, ("--focus-follows-window", Flag::Switch), FAIL_IF_NOOP],
        "move-node-to-workspace" => &[
            WRAP_AROUND,
            FAIL_IF_NOOP,
            WINDOW_ID,
            ("--focus-follows-window", Flag::Switch),
            ("--stdin", Flag::Switch),
            ("--no-stdin", Flag::Switch),
        ],
        "move-windows-to-workspace" => &[FAIL_IF_NOOP, ("--focus-follows-window", Flag::Switch), WORKSPACE],
        "move-workspace-to-monitor" => &[WRAP_AROUND, WORKSPACE],
        "reload-config" => &[("--no-gui", Flag::Switch), ("--dry-run", Flag::Switch), ("--warnings-as-errors", Flag::Switch)],
        "run-callback" => &[("--for-every-window", Flag::Switch), WINDOW_ID],
        "subscribe" => &[("--all", Flag::Switch), ("--no-send-initial", Flag::Switch)],
        "swap" => &[("--swap-focus", Flag::Switch), WRAP_AROUND, WINDOW_ID],
        "trigger-binding" => &[("--mode", Flag::Value("<mode-id>"))],
        "volume" => &[("--no-gui", Flag::Switch)],
        "workspace" => &[
            ("--auto-back-and-forth", Flag::Switch),
            ("--cycle-windows", Flag::Switch),
            WRAP_AROUND,
            FAIL_IF_NOOP,
            ("--stdin", Flag::Switch),
            ("--no-stdin", Flag::Switch),
        ],
        _ => &[],
    };

    let mut p = Parser {
        input: Input { args: &tail, index: 0, saw_dash_dash: false },
        flags,
        errors: vec![],
        seen: vec![],
        is_resize: name == "resize",
        aborted: false,
        help: false,
    };

    // Positional arguments
    let mut direction = None;
    let mut dir_or_dfs = None;
    let mut strings = None;
    let mut string = None;
    let mut toggle = None;
    let mut to_monitor = None;
    let mut to_workspace = None;
    let mut layout = None;
    let mut dimension = None;
    let mut resize_units = None;
    let mut mouse = None;
    let mut callback = None;
    let mut split = None;
    let mut subscribed = None;
    let mut lhs = None;
    let mut operator = None;
    let mut volume_action = None;
    let positional: Vec<Positional> = match name {
        "echo" => vec![
            dash_dash(true),
            custom(&mut strings, "<string>", |input| {
                let args = &input.args[input.index..];
                input.index = input.args.len();
                args.iter().map(|x| parse_format(x, true)).collect::<Res<Vec<_>>>()
            }),
        ],
        "enable" => vec![mandatory(&mut toggle, "(on|off|toggle)", |s| parse_enum(s, TOGGLES))],
        "eval" => vec![dash_dash(false), mandatory(&mut string, "<aerospace-shell-expr>", any_string)],
        "focus" => {
            vec![optional(mandatory(&mut dir_or_dfs, "", |s| parse_enum(s, DIRECTIONS_OR_DFS)))]
        }
        "focus-monitor" | "move-node-to-monitor" | "move-workspace-to-monitor" => {
            vec![dash_dash(false), custom(&mut to_monitor, MONITOR_TARGET, monitor_target)]
        }
        "fullscreen" | "macos-native-fullscreen" => vec![optional(mandatory(&mut toggle, "", on_off))],
        "join-with" | "move" => {
            vec![mandatory(&mut direction, "(left|down|up|right)", |s| parse_enum(s, DIRECTIONS))]
        }
        "layout" => vec![custom(
            &mut layout,
            "(accordion|tiles|horizontal|vertical|h_accordion|v_accordion|h_tiles|v_tiles|tiling|floating)",
            layouts,
        )],
        "mode" => vec![dash_dash(false), mandatory(&mut string, "<binding-mode>", any_string)],
        "move-mouse" => vec![mandatory(&mut mouse, "<mouse-position>", |s| parse_enum(s, MOUSE_TARGETS))],
        "workspace" | "move-node-to-workspace" => {
            vec![dash_dash(false), custom(&mut to_workspace, WORKSPACE_TARGET, workspace_target)]
        }
        "move-windows-to-workspace" => vec![dash_dash(false), mandatory(&mut string, "<workspace-name>", parse_workspace_name)],
        "summon-workspace" => vec![dash_dash(false), mandatory(&mut string, "<workspace>", parse_workspace_name)],
        "resize" => vec![
            mandatory(&mut dimension, "(smart|smart-opposite|width|height)", |s| parse_enum(s, DIMENSIONS)),
            mandatory(&mut resize_units, "[+|-]<number>", units),
        ],
        "run-callback" => vec![mandatory(&mut callback, "<callback>", |s| parse_enum(s, CALLBACKS))],
        "split" => vec![mandatory(&mut split, "(horizontal|vertical|opposite)", |s| parse_enum(s, SPLITS))],
        "subscribe" => vec![optional(custom(&mut subscribed, "", events))],
        "swap" => {
            vec![mandatory(&mut dir_or_dfs, "(left|down|up|right|dfs-next|dfs-prev)", |s| parse_enum(s, DIRECTIONS_OR_DFS))]
        }
        "test" | "test-not" => vec![
            mandatory(&mut lhs, "<lhs>", |s| match parse_format(s, false)?.as_slice() {
                [FormatToken::Var(var)] => Ok(*var),
                _ => Err("Left hand side must be a single interpolation variable".into()),
            }),
            mandatory(&mut operator, "<operator>", |s| parse_enum(s, &[("=", false), ("~=", true)])),
            mandatory(&mut string, "<rhs>", |s| match interpolation_tokens(s, '%')?.as_slice() {
                [RawToken::Literal(it)] => Ok(it.clone()),
                _ => Err("Right hand side doesn't allow interpolation variables".into()),
            }),
        ],
        "trigger-binding" => vec![dash_dash(false), mandatory(&mut string, "<binding>", any_string)],
        "volume" => vec![custom(&mut volume_action, VOLUME_UNION, volume)],
        _ => vec![],
    };
    p.run(positional);
    if p.help {
        return Err(ParseError::Help(help(name).into()));
    }

    // Values of the flags
    let window_id = p.wrapped("--window-id", parse_u32);
    let list_command = name.starts_with("list-");
    let workspace = if list_command { None } else { p.wrapped("--workspace", parse_workspace_name) };
    let dfs_index = p.wrapped("--dfs-index", parse_u32);
    let all_monitors = p.parsed("--boundaries", |s| parse_enum(s, BOUNDARIES)).unwrap_or(false);
    let (focus_edge, move_edge) = match name {
        "focus" => (p.parsed("--boundaries-action", |s| parse_enum(s, FOCUS_EDGES)), None),
        _ => (None, p.parsed("--boundaries-action", |s| parse_enum(s, MOVE_EDGES))),
    };
    let output = match name {
        "list-apps" => Some(p.output("%{app-pid}%{right-padding} | %{app-bundle-id}%{right-padding} | %{app-name}")),
        "list-monitors" => Some(p.output("%{monitor-id}%{right-padding} | %{monitor-name}")),
        "list-windows" => Some(p.output("%{window-id}%{right-padding} | %{app-name}%{right-padding} | %{window-title}")),
        "list-workspaces" => Some(p.output("%{workspace}")),
        _ => None,
    };
    let monitor_ids = p.monitors();
    let workspace_filters = if list_command { p.workspaces() } else { vec![] };
    let pid = p.wrapped("--pid", |s| s.parse::<i32>().map_err(|_| "Can't convert to Int32".into()));

    p.conflicts(match name {
        "focus" => &[&["--wrap-around", "--boundaries-action"], &["--wrap-around", "--boundaries"]],
        "layout" => &[
            &["--window-id", "--workspace"],
            &["--for-next-detected-window", "--window-id"],
            &["--for-next-detected-window", "--workspace"],
            &["--for-next-detected-window", "--root"],
            &["--for-next-detected-window", "--fail-if-noop"],
        ],
        "list-apps" | "list-monitors" => &OUTPUT_CONFLICTS,
        "list-modes" => &[&["--count", "--current"], &["--count", "--json"]],
        "list-windows" => &[
            &["--all", "--focused", "--workspace"],
            &["--all", "--focused", "--monitor"],
            OUTPUT_CONFLICTS[0],
            OUTPUT_CONFLICTS[1],
        ],
        "list-workspaces" => &[&["--all", "--focused", "--monitor"], OUTPUT_CONFLICTS[0], OUTPUT_CONFLICTS[1]],
        "workspace" | "move-node-to-workspace" => &[&["--stdin", "--no-stdin"]],
        "run-callback" => &[&["--for-every-window", "--window-id"]],
        _ => &[],
    });
    if !p.errors.is_empty() {
        return Err(join_errors(&p.errors).into());
    }

    let fail_if_noop = p.has("--fail-if-noop");
    let wrap = p.has("--wrap-around");
    let focus_follows = p.has("--focus-follows-window");
    let fail_if_fullscreen = p.has("--fail-if-fullscreen");
    let fail_if_native_fullscreen = p.has("--fail-if-macos-native-fullscreen");
    let stdin = p.has("--stdin").then_some(true).or(p.has("--no-stdin").then_some(false));
    let relative_workspace = matches!(to_workspace, Some(WorkspaceTarget::Relative(_)));
    let monitor_patterns = matches!(to_monitor, Some(MonitorTarget::Patterns(_)));
    if let Some(output) = output.as_ref().filter(|x| x.json) {
        let explicit = p.has("--format");
        if let Some(error) = json_format_error(&output.format).filter(|_| explicit) {
            return Err(error.to_string().into());
        }
    }

    // All mandatory positional arguments are present from here on
    let cmd = match name {
        "balance-sizes" => Cmd::BalanceSizes,
        "close" => Cmd::Close { quit_if_last: p.has("--quit-if-last-window") },
        "close-all-windows-but-current" => Cmd::CloseAllButCurrent { quit_if_last: p.has("--quit-if-last-window") },
        "config" => {
            let modes: Vec<_> =
                ["--get", "--major-keys", "--all-keys", "--config-path"].into_iter().filter(|x| p.has(x)).collect();
            let mode = match modes.as_slice() {
                [] => {
                    let message = "Mandatory flag is not specified (--get|--major-keys|--all-keys|--config-path)";
                    return Err(message.to_string().into());
                }
                ["--get"] => ConfigMode::Get(p.value("--get").unwrap().clone()),
                ["--major-keys"] => ConfigMode::MajorKeys,
                ["--all-keys"] => ConfigMode::AllKeys,
                ["--config-path"] => ConfigMode::ConfigPath,
                _ => return Err(format!("Conflicting flags are specified: {}", modes.join(", ")).into()),
            };
            deny(p.has("--keys") && !p.has("--get"), "--keys flag requires --get flag")?;
            deny(p.has("--json") && !p.has("--get"), "--json flag requires --get flag")?;
            Cmd::Config { mode, json: p.has("--json"), keys: p.has("--keys") }
        }
        "debug-windows" => Cmd::DebugWindows,
        "echo" => Cmd::Echo { args: strings.unwrap(), stderr: p.has("--stderr") },
        "enable" => {
            let state = toggle.unwrap();
            deny(state == Toggle::Toggle && fail_if_noop, "--fail-if-noop is incompatible with 'toggle' argument")?;
            Cmd::Enable { state, fail_if_noop }
        }
        "eval" => Cmd::Eval { expr: string.unwrap() },
        "true" => Cmd::True,
        "false" => Cmd::False,
        "flatten-workspace-tree" => Cmd::Flatten,
        "focus" => {
            let edge = if wrap { FocusEdge::WrapWorkspace } else { focus_edge.unwrap_or(FocusEdge::Stop) };
            deny(
                !all_monitors && edge == FocusEdge::WrapAllMonitors,
                "workspace and wrap-around-all-monitors is an invalid combination of values",
            )?;
            let others = p.seen.iter().filter(|x| x.0 != "--window-id").count() + dir_or_dfs.is_some() as usize;
            let target = match (dir_or_dfs, window_id, dfs_index) {
                (_, Some(_), _) if others > 0 => return Err("--window-id is incompatible with other options".to_string().into()),
                (_, Some(id), _) => FocusTarget::WindowId(id),
                (dir, _, Some(index)) => {
                    deny(dir.is_some() || p.seen.len() > 1, "--dfs-index is incompatible with other options")?;
                    FocusTarget::DfsIndex(index)
                }
                (Some(DirOrDfs::Dir(it)), ..) => FocusTarget::Dir(it),
                (Some(DirOrDfs::Dfs(it)), ..) => FocusTarget::Dfs(it),
                _ => {
                    let message = "Mandatory argument is missing. (left|down|up|right|dfs-next|dfs-prev), --window-id or --dfs-index is required";
                    return Err(message.to_string().into());
                }
            };
            deny(
                (fail_if_fullscreen || fail_if_native_fullscreen) && !matches!(target, FocusTarget::Dir(_)),
                "--fail-if-fullscreen/--fail-if-macos-native-fullscreen require using (left|down|up|right) argument",
            )?;
            deny(
                matches!(target, FocusTarget::Dfs(_)) && all_monitors,
                "(dfs-next|dfs-prev) only supports --boundaries workspace",
            )?;
            Cmd::Focus {
                target,
                all_monitors,
                edge,
                fail_if_fullscreen,
                fail_if_native_fullscreen,
                floating_as_tiling: !p.has("--ignore-floating"),
            }
        }
        "focus-back-and-forth" => Cmd::FocusBackAndForth,
        "focus-monitor" | "move-node-to-monitor" | "move-workspace-to-monitor" => {
            deny(wrap && monitor_patterns, "--wrap-around is incompatible with <monitor-pattern> argument")?;
            let target = to_monitor.unwrap();
            match name {
                "focus-monitor" => Cmd::FocusMonitor { target, wrap },
                "move-workspace-to-monitor" => Cmd::MoveWorkspaceToMonitor { target, wrap },
                _ => {
                    deny(
                        fail_if_noop && !monitor_patterns,
                        "--fail-if-noop is incompatible with (left|down|up|right|next|prev)",
                    )?;
                    Cmd::MoveNodeToMonitor { target, wrap, focus_follows, fail_if_noop }
                }
            }
        }
        "fullscreen" | "macos-native-fullscreen" => {
            let no_outer_gaps = p.has("--no-outer-gaps");
            deny(toggle == Some(Toggle::Off) && no_outer_gaps, "--no-outer-gaps is incompatible with 'off' argument")?;
            deny(toggle.is_none() && fail_if_noop, "--fail-if-noop requires 'on' or 'off' argument")?;
            let toggle = toggle.unwrap_or(Toggle::Toggle);
            match name {
                "fullscreen" => Cmd::Fullscreen { toggle, no_outer_gaps, fail_if_noop },
                _ => Cmd::NativeFullscreen { toggle, fail_if_noop },
            }
        }
        "join-with" => Cmd::JoinWith(direction.unwrap()),
        "layout" => {
            let toggle_between = layout.unwrap();
            let (root, for_next_detected) = (p.has("--root"), p.has("--for-next-detected-window"));
            let is_kind = |x: &LayoutDescription| matches!(x, LayoutDescription::Tiling | LayoutDescription::Floating);
            deny(
                root && toggle_between.iter().any(is_kind),
                "layout command: --root and tiling|floating are incompatible",
            )?;
            deny(
                for_next_detected && !(toggle_between.len() == 1 && is_kind(&toggle_between[0])),
                "layout command: --for-next-detected-window allows only one tiling|floating <target-layout> argument",
            )?;
            deny(workspace.is_some() && !root, "--workspace flag requires using an explicit --root flag")?;
            deny(fail_if_noop && toggle_between.len() != 1, "--fail-if-noop allows only one <target-layout> argument")?;
            Cmd::Layout { toggle_between, root, fail_if_noop, for_next_detected }
        }
        "list-apps" => Cmd::ListApps { hidden: p.yes_no("--macos-native-hidden"), output: output.unwrap() },
        "list-exec-env-vars" => Cmd::ListExecEnvVars,
        "list-modes" => Cmd::ListModes { current: p.has("--current"), count: p.has("--count"), json: p.has("--json") },
        "list-monitors" => {
            Cmd::ListMonitors { focused: p.yes_no("--focused"), mouse: p.yes_no("--mouse"), output: output.unwrap() }
        }
        "list-windows" => {
            let mut filter = WindowFilter {
                monitors: monitor_ids,
                focused: p.has("--focused"),
                workspaces: workspace_filters,
                pid,
                app_id: p.value("--app-bundle-id").cloned(),
            };
            let all = p.has("--all");
            deny(
                !filter.focused && !all && filter.monitors.is_empty() && filter.workspaces.is_empty(),
                "Mandatory option is not specified (--focused|--all|--monitor|--workspace)",
            )?;
            deny(
                all && filter != WindowFilter::default(),
                "--all conflicts with \"filtering\" flags. Please use '--monitor all' instead of '--all' alias",
            )?;
            deny(
                filter.focused && filter != WindowFilter { focused: true, ..Default::default() },
                "--focused conflicts with other \"filtering\" flags",
            )?;
            if all {
                filter.monitors = vec![MonitorId::All];
            }
            Cmd::ListWindows { filter, output: output.unwrap() }
        }
        "list-workspaces" => {
            let (all, focused) = (p.has("--all"), p.has("--focused"));
            let (mut monitors, mut visible, empty) = (monitor_ids, p.yes_no("--visible"), p.yes_no("--empty"));
            let filtered = !monitors.is_empty() || visible.is_some() || empty.is_some();
            deny(
                !all && !focused && monitors.is_empty(),
                "Mandatory option is not specified (--all|--focused|--monitor)",
            )?;
            deny(all && filtered, "--all conflicts with any other \"filtering\" options")?;
            deny(focused && filtered, "--focused conflicts with all other \"filtering\" options")?;
            if all {
                monitors = vec![MonitorId::All];
            }
            if focused {
                monitors = vec![MonitorId::Focused];
                visible = Some(true);
            }
            Cmd::ListWorkspaces { monitors, visible, empty, output: output.unwrap() }
        }
        "macos-native-minimize" => Cmd::NativeMinimize,
        "mode" => Cmd::Mode(string.unwrap()),
        "move" => Cmd::Move {
            direction: direction.unwrap(),
            all_monitors,
            edge: move_edge.unwrap_or(MoveEdge::CreateImplicitContainer),
            fail_if_fullscreen,
            fail_if_native_fullscreen,
        },
        "move-mouse" => {
            let target = mouse.unwrap();
            deny(
                fail_if_noop && !matches!(target, MouseTarget::WindowLazy | MouseTarget::MonitorLazy),
                "--fail-if-noop is only compatible with window-lazy-center or monitor-lazy-center",
            )?;
            Cmd::MoveMouse { target, fail_if_noop }
        }
        "move-node-to-workspace" => {
            deny(wrap && !relative_workspace, "--wrapAround requires using (prev|next) argument")?;
            deny(fail_if_noop && relative_workspace, "--fail-if-noop is incompatible with (next|prev)")?;
            deny(window_id.is_some() && relative_workspace, "--window-id is incompatible with (next|prev)")?;
            deny(stdin.is_some() && !relative_workspace, "--stdin and --no-stdin require using (next|prev) argument")?;
            Cmd::MoveNodeToWorkspace { target: to_workspace.unwrap(), wrap, focus_follows, fail_if_noop }
        }
        "move-windows-to-workspace" => Cmd::MoveWindowsToWorkspace { target: string.unwrap(), focus_follows, fail_if_noop },
        "reload-config" => Cmd::ReloadConfig {
            no_gui: p.has("--no-gui"),
            dry_run: p.has("--dry-run"),
            warnings_as_errors: p.has("--warnings-as-errors"),
        },
        "resize" => Cmd::Resize { dimension: dimension.unwrap(), units: resize_units.unwrap() },
        "run-callback" => {
            let (callback, every_window) = (callback.unwrap(), p.has("--for-every-window"));
            let detected = callback == Callback::WindowDetected;
            deny(every_window && !detected, "--for-every-window is only allowed with 'on-window-detected'")?;
            deny(window_id.is_some() && !detected, "--window-id is only allowed with 'on-window-detected'")?;
            Cmd::RunCallback { callback, every_window }
        }
        "split" => Cmd::Split(split.unwrap()),
        "subscribe" => {
            let events = subscribed.unwrap_or_default();
            let all = p.has("--all");
            deny(!all && events.is_empty(), "Either --all or at least one <event> must be specified")?;
            deny(all && !events.is_empty(), "--all conflicts with specifying individual events")?;
            let events = EventType::ALL.iter().map(|x| x.1).filter(|x| all || events.contains(x)).collect();
            Cmd::Subscribe { events, send_initial: !p.has("--no-send-initial") }
        }
        "summon-workspace" => Cmd::SummonWorkspace { target: string.unwrap(), fail_if_noop },
        "swap" => Cmd::Swap { target: dir_or_dfs.unwrap(), swap_focus: p.has("--swap-focus"), wrap },
        "test" | "test-not" => {
            Cmd::Test { not: name == "test-not", lhs: lhs.unwrap(), regex: operator.unwrap(), rhs: string.unwrap() }
        }
        "trigger-binding" => {
            deny(!p.has("--mode"), "--mode flag is mandatory")?;
            Cmd::TriggerBinding { mode: p.value("--mode").unwrap().clone(), binding: string.unwrap() }
        }
        "volume" => Cmd::Volume { action: volume_action.unwrap(), gui: !p.has("--no-gui") },
        "workspace" => {
            let (auto_back_and_forth, cycle_windows) = (p.has("--auto-back-and-forth"), p.has("--cycle-windows"));
            deny(wrap && !relative_workspace, "--wrapAround requires using (next|prev) argument")?;
            deny(auto_back_and_forth && relative_workspace, "--auto-back-and-forth is incompatible with (next|prev)")?;
            deny(fail_if_noop && relative_workspace, "--fail-if-noop is incompatible with (next|prev)")?;
            deny(auto_back_and_forth && fail_if_noop, "--fail-if-noop is incompatible with --auto-back-and-forth")?;
            deny(cycle_windows && relative_workspace, "--cycle-windows is incompatible with (next|prev)")?;
            deny(cycle_windows && auto_back_and_forth, "--cycle-windows is incompatible with --auto-back-and-forth")?;
            deny(cycle_windows && fail_if_noop, "--cycle-windows is incompatible with --fail-if-noop")?;
            deny(stdin.is_some() && !relative_workspace, "--stdin and --no-stdin require using (next|prev) argument")?;
            Cmd::Workspace { target: to_workspace.unwrap(), auto_back_and_forth, cycle_windows, wrap, fail_if_noop }
        }
        "workspace-back-and-forth" => Cmd::WorkspaceBackAndForth,
        _ => unreachable!("{name}"),
    };
    Ok(Command { raw: args.to_vec(), window_id, workspace, stdin, cmd })
}

// ---- Shell

pub type Script = crate::shell::Shell<Command>;

/// Parses a command of the config or an argument of eval
pub fn parse_script(raw: &str, allow_exec: bool, allow_eval: bool) -> Parsed<Script> {
    if let Some(script) = raw.strip_prefix("exec-and-forget").filter(|_| allow_exec) {
        // Three parts at most, like split(maxSplits: 2) in Swift, the last one is taken verbatim
        let words: Vec<_> = script.trim_start().splitn(2, char::is_whitespace).collect();
        let mut new_window_app = None;
        let mut script = script;
        if words[0] == "--new-window" {
            let rest = words.get(1).map_or("", |x| x.trim_start());
            let (app, tail) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            let valid = !app.starts_with('-') && app.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c));
            if app.is_empty() || !valid || tail.trim().is_empty() {
                return Err("Expected --new-window <app-bundle-id> <bash-script>".to_string().into());
            }
            new_window_app = Some(app.to_string());
            script = tail;
        }
        return Ok(Script::Cmd(Command {
            raw: vec![raw.into()],
            window_id: None,
            workspace: None,
            stdin: None,
            cmd: Cmd::ExecAndForget { script: script.trim().into(), new_window_app },
        }));
    }
    crate::shell::parse(raw)?.try_map(&mut |args| match parse_args(&args)? {
        Command { cmd: Cmd::Eval { .. }, .. } if !allow_eval => {
            Err("Illegal eval (Tip: nested evals are forbidden)".to_string().into())
        }
        it => Ok(it),
    })
}

/// Ported from the testParse* functions of Sources/AppBundleTests/command
#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> Res<Cmd> {
        match parse_script(s, true, true).map_err(|e| e.message())? {
            Script::Cmd(it) => Ok(it.cmd),
            _ => panic!(),
        }
    }

    #[test]
    fn errors() {
        for (input, expected) in [
            ("foo", "Unrecognized subcommand 'foo'"),
            ("exec-and-forget --new-window", "Expected --new-window <app-bundle-id> <bash-script>"),
            ("focus --boundaries left", "ERROR: Can't parse 'left'.\n       Possible values: (workspace|all-monitors-outer-frame)"),
            ("focus", "Mandatory argument is missing. (left|down|up|right|dfs-next|dfs-prev), --window-id or --dfs-index is required"),
            ("focus --window-id 42 --ignore-floating", "--window-id is incompatible with other options"),
            ("layout --root accordion tiling", "layout command: --root and tiling|floating are incompatible"),
            ("layout --workspace 2 tiles", "--workspace flag requires using an explicit --root flag"),
            ("layout --workspace 2 --window-id 2 tiles", "ERROR: Conflicting options: --window-id, --workspace"),
            ("layout --fail-if-noop accordion tiling", "--fail-if-noop allows only one <target-layout> argument"),
            ("layout --for-next-detected-window --fail-if-noop floating", "ERROR: Conflicting options: --fail-if-noop, --for-next-detected-window"),
            ("move-node-to-workspace --fail-if-noop next", "--fail-if-noop is incompatible with (next|prev)"),
            ("move-node-to-workspace --stdin foo", "--stdin and --no-stdin require using (next|prev) argument"),
            ("move-node-to-workspace -- prev", "ERROR: 'prev' is a reserved workspace name"),
            ("move-node-to-workspace --", "ERROR: Argument '(<workspace-name>|next|prev)' is mandatory"),
            ("workspace my mail", "ERROR: Unknown argument 'mail'"),
            ("workspace --foo", "ERROR: Unknown flag '--foo'\nERROR: Argument '(<workspace-name>|next|prev)' is mandatory"),
            ("workspace --cycle-windows --fail-if-noop a", "--cycle-windows is incompatible with --fail-if-noop"),
            ("resize smart", "ERROR: Argument '[+|-]<number>' is mandatory"),
            ("volume set 101", "ERROR: 101 must be in range from 0 to 100"),
            ("list-windows --all --app-id foo", "--all conflicts with \"filtering\" flags. Please use '--monitor all' instead of '--all' alias"),
            ("list-windows --all --json --format '%{window-id} | %{app-name}'", "Only interpolation variables and spaces are allowed in '--format' when '--json' is used"),
            ("subscribe focus-changed focus-changed", "ERROR: Duplicate event 'focus-changed'"),
            ("mode a b", "ERROR: Unknown argument 'b'"),
            ("test a = b", "ERROR: Left hand side must be a single interpolation variable"),
        ] {
            assert_eq!(parse(input), Err(expected.into()), "{input}");
        }
    }

    #[test]
    fn success() {
        assert_eq!(parse("resize smart -50"), Ok(Cmd::Resize { dimension: Dimension::Smart, units: Units::Subtract(50) }));
        assert_eq!(parse("mode -- main"), Ok(Cmd::Mode("main".into())));
        assert_eq!(
            parse("exec-and-forget --new-window foo.exe start \"a b\" && c"),
            Ok(Cmd::ExecAndForget { script: "start \"a b\" && c".into(), new_window_app: Some("foo.exe".into()) })
        );
        assert_eq!(
            parse("workspace -- foo"),
            Ok(Cmd::Workspace {
                target: WorkspaceTarget::Direct("foo".into()),
                auto_back_and_forth: false,
                cycle_windows: false,
                wrap: false,
                fail_if_noop: false
            })
        );
        assert_eq!(
            parse("focus-monitor -- left 2"),
            Ok(Cmd::FocusMonitor {
                target: MonitorTarget::Patterns(vec![
                    MonitorDescription::Pattern(Regex::new("left").unwrap()),
                    MonitorDescription::SequenceNumber(2)
                ]),
                wrap: false
            })
        );
        assert_eq!(parse("echo -- a -b"), parse("echo -- 'a' '-b'"));
    }

    #[test]
    fn every_subcommand_has_a_parser() {
        for (name, _) in crate::help::SUBCOMMANDS.iter().filter(|x| x.0 != "exec-and-forget") {
            let result = parse_args(&[name.to_string(), "--help".into()]);
            assert!(matches!(result, Err(ParseError::Help(_))), "{name}");
            let _ = parse_args(&[name.to_string()]);
        }
    }
}
