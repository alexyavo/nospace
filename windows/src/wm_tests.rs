//! Tests of the whole model on a fake platform. Most of them are ported from Sources/AppBundleTests

use crate::args::parse_script;
use crate::commands::{Env, Output};
use crate::config::*;
use crate::platform::fake::*;
use crate::platform::*;
use crate::tree::*;
use crate::util::*;
use crate::wm::Wm;

struct Test {
    wm: Wm,
    os: Fake,
}

fn test_config() -> Config {
    let mut config = Config { flatten_containers: false, opposite_orientation: false, ..Config::default() };
    config.default_orientation = Some(Orientation::H);
    config.modes = [(MAIN_MODE.to_string(), Mode::new())].into();
    config
}

fn with_monitors(monitors: Vec<Monitor>) -> Test {
    let os = Fake::default();
    os.0.borrow_mut().monitors = monitors;
    let mut wm = Wm::new(Box::new(os.clone()), test_config());
    wm.init_workspaces();
    Test { wm, os }
}

fn new() -> Test {
    with_monitors(vec![monitor("test", 0.0, 0.0, 1920.0, 1080.0)])
}

fn two_monitors() -> Test {
    with_monitors(vec![monitor("left", 0.0, 0.0, 1920.0, 1080.0), monitor("right", 1920.0, 0.0, 1920.0, 1080.0)])
}

impl Test {
    /// Parses a layout like "h_tiles[1, v_tiles[2*, 3:4]]", where * is the focused window, and :4 is the weight
    fn layout(&mut self, workspace: &str, spec: &str) -> &mut Self {
        let root = self.wm.root(workspace);
        let node = self.wm.workspace(workspace);
        self.wm.tree.delete(root);
        let mut focused = None;
        let rest = self.parse(node, spec, &mut focused);
        assert_eq!(rest, "");
        if let Some(window) = focused {
            assert!(self.wm.focus_window(window));
        }
        self
    }

    fn parse<'a>(&mut self, parent: NodeId, spec: &'a str, focused: &mut Option<NodeId>) -> &'a str {
        let end = spec.find(['[', ',', ']']).unwrap_or(spec.len());
        let (name, mut rest) = spec.split_at(end);
        if let Some(children) = rest.strip_prefix('[') {
            let (orientation, layout) = match name {
                "h_tiles" => (Orientation::H, Layout::Tiles),
                "v_tiles" => (Orientation::V, Layout::Tiles),
                "h_accordion" => (Orientation::H, Layout::Accordion),
                "v_accordion" => (Orientation::V, Layout::Accordion),
                it => panic!("{it}"),
            };
            let id = self.wm.tree.create_tiling(orientation, layout, parent, 1.0, LAST);
            rest = children;
            while !rest.starts_with(']') {
                rest = self.parse(id, rest, focused);
                rest = rest.strip_prefix(", ").unwrap_or(rest);
            }
            return &rest[1..];
        }
        let is_focused = name.ends_with('*');
        let (id, weight) = name.trim_end_matches('*').split_once(':').unwrap_or((name.trim_end_matches('*'), "1"));
        let node = self.window(id.parse().unwrap());
        self.wm.tree.bind(node, parent, weight.parse().unwrap(), LAST);
        if is_focused {
            *focused = Some(node);
        }
        rest
    }

    fn window(&mut self, id: WindowId) -> NodeId {
        self.os.add_window(id, "app.exe");
        let app = App { pid: 1, id: "app.exe".into(), name: "App".into(), path: String::new() };
        self.wm.tree.create(Kind::Window(Window {
            id,
            app,
            dialog: false,
            fullscreen: false,
            no_outer_gaps: false,
            last_floating_size: None,
            prev_parent: None,
        }))
    }

    fn floating(&mut self, workspace: &str, id: WindowId) -> NodeId {
        let node = self.window(id);
        self.wm.bind_as_floating(node, workspace);
        node
    }

    fn run_with(&mut self, command: &str, stdin: &str) -> Output {
        let script = parse_script(command, true, true).unwrap_or_else(|e| panic!("{}", e.message()));
        self.wm.run_script(&script, &Env::default(), stdin)
    }
    fn run(&mut self, command: &str) -> i32 {
        self.run_with(command, "").exit_code
    }
    fn ok(&mut self, command: &str) -> &mut Self {
        let result = self.run_with(command, "");
        assert_eq!(result.exit_code, 0, "{command}: {result:?}");
        self
    }
    fn out(&mut self, command: &str) -> String {
        let result = self.run_with(command, "");
        assert_eq!(result.exit_code, 0, "{command}: {result:?}");
        result.stdout.join("\n")
    }

    #[track_caller]
    fn expect(&mut self, workspace: &str, layout: &str) -> &mut Self {
        let root = self.wm.root(workspace);
        assert_eq!(self.wm.tree.describe(root), layout);
        self
    }
    #[track_caller]
    fn expect_focus(&mut self, window: impl Into<Option<WindowId>>) -> &mut Self {
        assert_eq!(self.wm.focus().window.map(|x| self.wm.tree.win(x).id), window.into());
        self
    }
    #[track_caller]
    fn expect_workspace(&mut self, name: &str) -> &mut Self {
        assert_eq!(self.wm.focus().workspace, name);
        self
    }
    fn weight(&self, window: WindowId) -> f64 {
        self.wm.tree.node(self.wm.window_node(window).unwrap()).weight
    }

    fn connect(&mut self, monitors: &[&Monitor]) {
        self.os.0.borrow_mut().monitors = monitors.iter().map(|x| (*x).clone()).collect();
        self.wm.gc_monitors();
    }
    fn activate(&mut self, assignment: &[(&str, &Monitor)]) {
        for (workspace, monitor) in assignment {
            assert!(self.wm.set_active_workspace(&monitor.uuid, workspace));
        }
    }
    fn active(&mut self, monitor: &Monitor) -> String {
        self.wm.active_workspace(&monitor.uuid)
    }
    fn monitor_of(&mut self, workspace: &str) -> String {
        self.wm.workspace(workspace);
        self.wm.workspace_monitor(workspace).uuid.clone()
    }

    /// A window opens like in the real life
    fn open(&mut self, id: WindowId, app: &str) -> &mut Self {
        self.os.add_window(id, app);
        self.os.0.borrow_mut().foreground = Some(id);
        self.wm.refresh();
        self
    }
    fn close(&mut self, id: WindowId) -> &mut Self {
        self.os.0.borrow_mut().windows.retain(|x| x.id != id);
        self.wm.refresh();
        self
    }
    fn press(&mut self, command: &str) -> &mut Self {
        let script = parse_script(command, true, true).unwrap_or_else(|e| panic!("{}", e.message()));
        self.wm.session(|wm| wm.run_script(&script, &Env::default(), ""));
        self.wm.refresh();
        self
    }
    fn hidden(&self) -> Vec<WindowId> {
        let mut hidden = self.os.0.borrow().hidden.clone();
        hidden.sort();
        hidden
    }
    fn foreground(&self) -> Option<WindowId> {
        self.os.0.borrow().foreground
    }
}

// ---- move, join-with, swap, split

#[test]
fn move_command() {
    for (before, command, after) in [
        ("h_tiles[1*, 2]", "move right", "h_tiles[2, 1]"),
        ("h_tiles[0, 1*, h_tiles[h_tiles[2]]]", "move right", "h_tiles[0, h_tiles[1, h_tiles[2]]]"),
        ("h_tiles[1, 2*, 3]", "move up", "v_tiles[2, h_tiles[1, 3]]"),
        ("h_tiles[1*, 2, 3]", "move --boundaries-action stop left", "h_tiles[1, 2, 3]"),
        ("h_tiles[1*, 2, 3]", "move --boundaries-action stop up", "h_tiles[1, 2, 3]"),
        ("h_tiles[1, 2*, 3]", "move --boundaries-action stop left", "h_tiles[2, 1, 3]"),
        ("h_tiles[1, v_tiles[2*, 3]]", "move --boundaries-action stop right", "h_tiles[1, v_tiles[3], 2]"),
        ("h_tiles[1, v_tiles[2*, 3, 4]]", "move left", "h_tiles[1, 2, v_tiles[3, 4]]"),
        ("h_tiles[1*, 2]", "join-with right", "h_tiles[v_tiles[1, 2]]"),
        ("h_tiles[1, 2*]", "join-with left", "h_tiles[v_tiles[1, 2]]"),
        ("h_tiles[1, 2*]", "split vertical", "h_tiles[1, v_tiles[2]]"),
        ("h_tiles[1*]", "split opposite", "v_tiles[1]"),
        ("h_tiles[1*, 2, 3]", "swap right", "h_tiles[2, 1, 3]"),
        ("h_tiles[1*, 2, 3]", "swap --wrap-around left", "h_tiles[3, 2, 1]"),
        ("h_tiles[1, v_tiles[2, 3*]]", "swap dfs-prev", "h_tiles[1, v_tiles[3, 2]]"),
        ("h_tiles[1, v_tiles[2, h_tiles[3*]]]", "flatten-workspace-tree", "h_tiles[1, 2, 3]"),
    ] {
        new().layout("a", before).ok(command).expect("a", after);
    }
    let mut t = new();
    assert_eq!(t.layout("a", "h_tiles[1*, 2]").run("move --boundaries-action fail left"), 2);
    assert_eq!(t.run("swap left"), 2);
    assert_eq!(t.run("join-with up"), 2);
}

#[test]
fn move_into_the_most_recent_container() {
    let mut t = new();
    t.layout("a", "h_tiles[0, 1*, v_tiles[h_tiles[2, 3], 4]]");
    let window = t.wm.window_node(3).unwrap();
    t.wm.tree.mark_mru(window);
    let window = t.wm.window_node(1).unwrap();
    t.wm.focus_window(window);
    t.ok("move right").expect("a", "h_tiles[0, v_tiles[h_tiles[1, 2, 3], 4]]");
}

#[test]
fn move_keeps_weights() {
    let mut t = new();
    t.layout("a", "h_tiles[1:1, 2:2*]").ok("move left");
    assert_eq!((t.weight(2), t.weight(1)), (2.0, 1.0));
}

#[test]
fn move_with_normalization() {
    let mut t = new();
    t.wm.config.flatten_containers = true;
    t.layout("a", "h_tiles[1, 2*]").ok("move right").expect("a", "h_tiles[1, 2]").expect_focus(2);
}

#[test]
fn opposite_orientation_normalization() {
    let mut t = new();
    t.wm.config.flatten_containers = true;
    t.wm.config.opposite_orientation = true;
    t.layout("a", "h_tiles[1, h_tiles[2*, 3]]").ok("true").expect("a", "h_tiles[1, v_tiles[2, 3]]");
    t.ok("layout horizontal").expect("a", "v_tiles[1, h_tiles[2, 3]]");
}

#[test]
fn move_to_another_monitor_and_back() {
    let mut t = two_monitors();
    t.layout("1", "h_tiles[1, 2*]").layout("2", "h_tiles[3]");
    assert_eq!(t.run("move --boundaries all-monitors-outer-frame right"), 0);
    t.expect("1", "h_tiles[1]").expect("2", "h_tiles[2, 3]").expect_focus(2).expect_workspace("2");
    t.ok("move --boundaries all-monitors-outer-frame left").expect("1", "h_tiles[1, 2]").expect_workspace("1");
}

// ---- resize, layout

#[test]
fn resize() {
    for (layout, command, weights) in [
        ("h_tiles[1:4*, 2:4, 3:4]", "resize width +2", vec![(1, 6.0), (2, 3.0), (3, 3.0)]),
        ("h_tiles[1:4*, 2:4, 3:4]", "resize width -2", vec![(1, 2.0), (2, 5.0), (3, 5.0)]),
        ("h_tiles[1:4*, 2:4, 3:4]", "resize width 6", vec![(1, 6.0), (2, 3.0), (3, 3.0)]),
        ("h_tiles[0, v_tiles[1:4*, 2:4]]", "resize height +2", vec![(1, 6.0), (2, 2.0)]),
        ("h_tiles[0, v_tiles[1:4*, 2:4]]", "resize smart +2", vec![(0, 1.0), (1, 6.0), (2, 2.0)]),
        ("h_tiles[0, v_tiles[1:4*, 2:4]]", "resize smart-opposite +2", vec![(0, -1.0), (1, 4.0), (2, 4.0)]),
        ("h_tiles[1:4*, 2:4]", "balance-sizes", vec![(1, 1.0), (2, 1.0)]),
    ] {
        let mut t = new();
        t.layout("a", layout).ok(command);
        for (window, weight) in weights {
            assert_eq!(t.weight(window), weight, "{command}: {window}");
        }
    }
    assert_eq!(new().run("resize width +2"), 2);
}

#[test]
fn layout_command() {
    let mut t = new();
    t.layout("a", "h_tiles[1, v_tiles[2*, 3]]");
    t.ok("layout tiles accordion").expect("a", "h_tiles[1, v_accordion[2, 3]]");
    t.ok("layout tiles accordion").expect("a", "h_tiles[1, v_tiles[2, 3]]");
    t.ok("layout --root v_accordion").expect("a", "v_accordion[1, v_tiles[2, 3]]");
    t.ok("layout floating tiling").expect("a", "v_accordion[1, v_tiles[3]]").expect_focus(2);
    assert_eq!(t.run("layout h_tiles"), 2);
    // Next to the most recent tiling window. The floating one was the most recent, so the end of the root is used
    t.ok("layout floating tiling").expect_focus(2);
    assert!(t.wm.tree.tiling_parent(t.wm.window_node(2).unwrap()).is_some());
    assert_eq!(t.run("layout --fail-if-noop tiling"), 2);
}

// ---- focus

#[test]
fn focus_command() {
    let mut t = new();
    t.layout("a", "h_tiles[1, v_tiles[2, 3], 4*]");
    t.ok("focus left").expect_focus(3).ok("focus up").expect_focus(2).ok("focus left").expect_focus(1);
    t.ok("focus left").expect_focus(1);
    assert_eq!(t.run("focus --boundaries-action fail left"), 2);
    t.ok("focus --boundaries-action wrap-around-the-workspace left").expect_focus(4);
    t.ok("focus --dfs-index 1").expect_focus(2).ok("focus dfs-next").expect_focus(3);
    t.ok("focus --window-id 1").expect_focus(1).ok("focus-back-and-forth").expect_focus(3);
    assert_eq!(t.run("focus --window-id 100"), 2);
}

#[test]
fn focus_floating_as_tiling() {
    let mut t = new();
    t.layout("a", "h_tiles[1*, 2]");
    t.floating("a", 3);
    t.wm.layout_workspaces();
    // In the middle between the tiling windows, but closer to the first one
    t.wm.platform.set_rect(3, Rect::new(700.0, 100.0, 300.0, 300.0));
    let window = t.wm.window_node(1).unwrap();
    t.wm.focus_window(window);
    t.ok("focus right").expect_focus(3).ok("focus right").expect_focus(2).ok("focus left").expect_focus(3);
    t.ok("focus right").ok("focus --ignore-floating left").expect_focus(1).expect("a", "h_tiles[1, 2]");
}

#[test]
fn focus_across_monitors() {
    let mut t = two_monitors();
    t.layout("1", "h_tiles[1, 2*]").layout("2", "h_tiles[3, 4]");
    t.ok("focus --boundaries all-monitors-outer-frame right").expect_workspace("2").expect_focus(4);
    t.ok("focus-monitor left").expect_focus(2);
    t.ok("focus --boundaries all-monitors-outer-frame --boundaries-action wrap-around-all-monitors left").expect_focus(1);
    t.ok("focus --boundaries all-monitors-outer-frame --boundaries-action wrap-around-all-monitors left").expect_focus(4);
    assert_eq!(t.run("focus-monitor right"), 2);
    t.ok("focus-monitor --wrap-around next").expect_workspace("1");
}

// ---- workspaces

#[test]
fn workspace_command() {
    let mut t = new();
    t.ok("workspace a").expect_workspace("a").ok("workspace b").expect_workspace("b");
    let result = t.run_with("workspace b", "");
    let message = "Workspace 'b' is already focused. Tip: use --fail-if-noop to exit with non-zero code";
    assert_eq!((result.exit_code, result.stderr), (0, vec![message.to_string()]));
    assert_eq!(t.run("workspace --fail-if-noop b"), 2);
    t.ok("workspace --auto-back-and-forth b").expect_workspace("a");
    t.ok("workspace-back-and-forth").expect_workspace("b");
}

#[test]
fn empty_workspace_moves_to_the_focused_monitor() {
    let mut t = two_monitors();
    t.ok("workspace b").expect_workspace("b");
    assert_eq!((t.monitor_of("b"), t.monitor_of("2")), ("left".into(), "right".into()));
    t.ok("workspace 2").expect_workspace("2");
    assert_eq!(t.monitor_of("2"), "left");
    // A workspace with windows is focused where it is
    let right = t.wm.active_workspace("right");
    t.layout(&right, "h_tiles[1]").ok(&format!("workspace {right}"));
    assert_eq!(t.monitor_of(&right), "right");
}

#[test]
fn cycle_windows() {
    let mut t = new();
    t.layout("a", "h_tiles[1*, v_tiles[2, 3]]");
    t.floating("a", 4);
    let window = t.wm.window_node(1).unwrap();
    t.wm.focus_window(window);
    for expected in [2, 3, 4, 1] {
        t.ok("workspace --cycle-windows a").expect_focus(expected);
    }
    t.ok("workspace b").ok("workspace --cycle-windows a").expect_focus(1);
}

#[test]
fn next_prev_workspace() {
    let mut t = new();
    t.wm.config.persistent_workspaces = ["1", "2", "10"].map(String::from).into();
    t.ok("workspace 2").ok("workspace next").expect_workspace("10");
    assert_eq!(t.run("workspace next"), 2);
    t.ok("workspace --wrap-around next").expect_workspace("1");
    assert_eq!(t.run_with("workspace --stdin next", "1 foo\nbar").exit_code, 0);
    t.expect_workspace("foo");
}

#[test]
fn move_node_to_workspace() {
    let mut t = new();
    t.layout("a", "h_tiles[1, 2*]").ok("move-node-to-workspace b");
    t.expect("a", "h_tiles[1]").expect("b", "h_tiles[2]").expect_workspace("a").expect_focus(1);
    t.ok("move-node-to-workspace --focus-follows-window b").expect("b", "h_tiles[2, 1]").expect_workspace("b");
    let result = t.run_with("move-node-to-workspace b", "");
    assert!(result.stderr[0].starts_with("Window '1' already belongs to workspace 'b'"));
}

#[test]
fn move_windows_to_workspace() {
    let mut t = new();
    t.layout("a", "v_tiles[1, 2*]").layout("b", "h_tiles[3]");
    t.ok("move-windows-to-workspace c").expect("c", "v_tiles[1, 2]").expect_workspace("a");
    t.ok("move-windows-to-workspace --workspace c --focus-follows-window b");
    t.expect("b", "h_tiles[3, v_tiles[1, 2]]").expect_workspace("b").expect_focus(2);
    assert_eq!(t.run("move-windows-to-workspace --fail-if-noop b"), 2);
}

#[test]
fn summon_and_move_workspace() {
    let mut t = two_monitors();
    t.layout("1", "h_tiles[1*]").layout("2", "h_tiles[2]");
    t.ok("summon-workspace 2").expect_workspace("2");
    assert_eq!(t.monitor_of("2"), "left");
    t.ok("move-workspace-to-monitor right");
    assert_eq!(t.monitor_of("2"), "right");
    t.expect_workspace("2");
}

#[test]
fn force_assignment() {
    let mut t = two_monitors();
    let right = crate::args::parse_monitor_description("right").unwrap();
    t.wm.config.force_assignment = [("x".to_string(), vec![right])].into();
    t.ok("workspace x").expect_workspace("x");
    assert_eq!(t.monitor_of("x"), "right");
    assert_eq!(t.run("move-workspace-to-monitor left"), 2);
}

// ---- displays. Ported from DisplayConfigurationChangeTest

fn at(uuid: &str, x: f64) -> Monitor {
    monitor(uuid, x, 0.0, 1920.0, 1080.0)
}

#[test]
fn monitors_are_identified_by_uuid() {
    let (laptop, external) = (at("laptop", 0.0), at("external", 1920.0));
    let mut t = with_monitors(vec![laptop.clone(), external.clone()]);
    t.activate(&[("1", &laptop), ("2", &external)]);
    let (laptop, external) = (at("laptop", -1920.0), at("external", 0.0));
    t.connect(&[&laptop, &external]);
    assert_eq!((t.active(&laptop), t.active(&external)), ("1".into(), "2".into()));
}

#[test]
fn assignment_is_remembered_per_display_setup() {
    let (laptop, external) = (at("laptop", 0.0), at("external", 1920.0));
    let mut t = with_monitors(vec![laptop.clone(), external.clone()]);
    t.activate(&[("3", &laptop), ("4", &external), ("1", &laptop), ("2", &external)]);
    t.connect(&[&laptop]);
    assert_eq!(t.active(&laptop), "1");
    assert!(!t.wm.is_visible("2"));
    assert_eq!(t.monitor_of("2"), "laptop");
    t.activate(&[("4", &laptop)]);
    t.connect(&[&laptop, &external]);
    assert_eq!((t.active(&laptop), t.active(&external)), ("1".into(), "2".into()));
    assert_eq!((t.monitor_of("3"), t.monitor_of("4")), ("laptop".into(), "external".into()));
    t.connect(&[&laptop]);
    assert_eq!(t.active(&laptop), "4");
}

#[test]
fn deleted_workspace_returns_to_its_monitor() {
    let (laptop, external) = (at("laptop", 0.0), at("external", 1920.0));
    let mut t = with_monitors(vec![laptop, external.clone()]);
    t.activate(&[("5", &external), ("6", &external)]);
    t.wm.gc_workspaces();
    assert!(t.wm.find_workspace("5").is_none());
    assert_eq!(t.monitor_of("5"), "external");
}

#[test]
fn different_monitor_at_the_same_position() {
    let (laptop, a, b) = (at("laptop", 0.0), at("a", 1920.0), at("b", 1920.0));
    let mut t = with_monitors(vec![laptop.clone(), a.clone()]);
    t.activate(&[("1", &laptop), ("2", &a)]);
    t.connect(&[&laptop, &b]);
    assert_eq!(t.active(&b), "2");
    t.activate(&[("3", &b)]);
    t.connect(&[&laptop, &a]);
    assert_eq!((t.active(&laptop), t.active(&a)), ("1".into(), "2".into()));
    t.connect(&[&laptop, &b]);
    assert_eq!((t.active(&laptop), t.active(&b)), ("1".into(), "3".into()));
}

#[test]
fn new_desk_adapts_the_most_similar_display_setup() {
    let laptop = monitor("laptop", 0.0, 0.0, 1496.0, 967.0);
    let regular = monitor("old-regular", 1496.0, 0.0, 2560.0, 1440.0);
    let vertical = monitor("old-vertical", 4056.0, 0.0, 1440.0, 2560.0);
    let mut t = with_monitors(vec![laptop.clone(), regular.clone(), vertical.clone()]);
    t.activate(&[("C", &laptop), ("1", &laptop), ("D", &regular), ("A", &regular), ("Q", &vertical)]);
    t.connect(&[&laptop]);
    let new_vertical = monitor("new-vertical", -1440.0, 0.0, 1440.0, 2560.0);
    let new_regular = monitor("new-regular", 0.0, 0.0, 3008.0, 1692.0);
    let laptop = monitor("laptop", 3008.0, 0.0, 1496.0, 967.0);
    t.connect(&[&new_vertical, &new_regular, &laptop]);
    assert_eq!((t.active(&new_vertical), t.active(&new_regular)), ("Q".into(), "A".into()));
    assert_eq!(t.active(&laptop), "1");
    assert_eq!((t.monitor_of("D"), t.monitor_of("C")), ("new-regular".into(), "laptop".into()));
}

#[test]
fn alike_monitors_are_paired_by_position() {
    let (laptop, left, right) = (at("laptop", 0.0), at("home-left", 1920.0), at("home-right", 3840.0));
    let mut t = with_monitors(vec![laptop.clone(), left.clone(), right.clone()]);
    t.activate(&[("L", &left), ("R", &right)]);
    let (left, right) = (at("office-left", 1920.0), at("office-right", 3840.0));
    t.connect(&[&laptop, &right, &left]);
    assert_eq!((t.active(&left), t.active(&right)), ("L".into(), "R".into()));
}

#[test]
fn desk_connected_one_by_one() {
    let laptop = monitor("laptop", 3008.0, 0.0, 1496.0, 967.0);
    let wide = monitor("office-wide", 0.0, 0.0, 3008.0, 1692.0);
    let vertical = monitor("office-vertical", -1440.0, 0.0, 1440.0, 2560.0);
    let mut t = with_monitors(vec![vertical.clone(), wide.clone(), laptop.clone()]);
    t.activate(&[("C", &laptop), ("D", &wide), ("A", &wide), ("Q", &vertical)]);
    let alone = monitor("laptop", 0.0, 0.0, 1728.0, 1117.0);
    t.connect(&[&alone]);
    t.activate(&[("A", &alone), ("D", &alone), ("Q", &alone), ("C", &alone)]);
    let laptop = monitor("laptop", -1728.0, 0.0, 1728.0, 1117.0);
    let wide = monitor("home-wide", 0.0, 0.0, 3200.0, 1800.0);
    let vertical = monitor("home-vertical", 3200.0, 0.0, 1440.0, 2560.0);
    t.connect(&[&laptop, &vertical]);
    t.connect(&[&laptop, &vertical, &wide]);
    assert_eq!((t.active(&wide), t.active(&vertical), t.active(&laptop)), ("A".into(), "Q".into(), "C".into()));
    assert_eq!(t.monitor_of("D"), "home-wide");
}

#[test]
fn layout_is_transposed_on_a_tall_monitor() {
    let wide = monitor("wide", 0.0, 0.0, 2560.0, 1440.0);
    let tall = monitor("tall", 2560.0, 0.0, 1440.0, 2560.0);
    let mut t = with_monitors(vec![wide.clone(), tall.clone()]);
    t.activate(&[("1", &wide)]);
    t.layout("1", "h_tiles[1:2, v_tiles[2, 3]]");
    t.wm.fit_layout_orientation("1");
    t.activate(&[("1", &tall)]);
    t.wm.fit_layout_orientation("1");
    t.expect("1", "v_tiles[1, h_tiles[2, 3]]");
    assert_eq!(t.weight(1), 2.0);
    t.activate(&[("1", &wide)]);
    t.wm.fit_layout_orientation("1");
    t.expect("1", "h_tiles[1, v_tiles[2, 3]]");
}

// ---- the whole life cycle

#[test]
fn windows_are_tiled_and_hidden() {
    let mut t = new();
    t.wm.config.gaps.inner_horizontal = Dynamic::Constant(10);
    t.wm.config.gaps.left = Dynamic::Constant(20);
    t.open(1, "a.exe").open(2, "b.exe");
    assert_eq!(t.os.rect_of(1), Rect::new(20.0, 0.0, 945.0, 1080.0));
    assert_eq!(t.os.rect_of(2), Rect::new(975.0, 0.0, 945.0, 1080.0));
    t.press("workspace 5");
    assert_eq!((t.hidden(), t.foreground()), (vec![1, 2], None));
    t.open(3, "c.exe").expect_focus(3);
    assert_eq!(t.os.rect_of(3), Rect::new(20.0, 0.0, 1900.0, 1080.0));
    t.press("workspace 1");
    assert_eq!((t.hidden(), t.foreground()), (vec![3], Some(2)));
    t.close(2).expect_focus(1);
    assert_eq!((t.foreground(), t.os.rect_of(1).w), (Some(1), 1900.0));
}

#[test]
fn alt_tab_switches_the_workspace() {
    let mut t = new();
    t.open(1, "a.exe").press("workspace 2").open(2, "b.exe");
    t.os.0.borrow_mut().foreground = Some(1);
    t.wm.refresh();
    t.expect_workspace("1").expect_focus(1);
    assert_eq!(t.hidden(), [2]);
}

#[test]
fn closing_the_last_window_stays_on_the_workspace() {
    let mut t = new();
    t.open(1, "a.exe").press("workspace 2").open(2, "b.exe");
    // Windows activates the next window, although it's hidden
    t.os.0.borrow_mut().windows.retain(|x| x.id != 2);
    t.os.0.borrow_mut().foreground = Some(1);
    t.wm.refresh();
    t.expect_workspace("2").expect_focus(None);
    assert_eq!(t.foreground(), None);
}

#[test]
fn closing_after_the_focus_has_moved() {
    let mut t = new();
    t.open(1, "a.exe").press("workspace 2").open(2, "b.exe");
    // Windows activates the next window before the closed one disappears
    t.os.0.borrow_mut().foreground = Some(1);
    t.wm.refresh();
    t.expect_workspace("1");
    t.close(2).expect_workspace("2");
}

#[test]
fn minimize_and_restore() {
    let mut t = new();
    t.open(1, "a.exe").open(2, "b.exe").open(3, "c.exe");
    t.wm.platform.minimize(3);
    t.wm.refresh();
    t.expect("1", "h_tiles[1, 2]").expect_focus(2);
    assert_eq!(t.foreground(), Some(2));
    t.press("workspace 2");
    t.wm.platform.unminimize(3);
    t.wm.platform.focus(3);
    t.wm.refresh();
    t.expect("2", "h_tiles[3]").expect_focus(3);
}

#[test]
fn maximized_window() {
    let mut t = new();
    t.open(1, "a.exe").open(2, "b.exe");
    // The window has just appeared. Its maximized state is ignored
    t.wm.platform.set_maximized(2, true);
    t.wm.refresh();
    t.expect("1", "h_tiles[1, 2]");
    t.wm.ignored_maximize.clear();
    t.wm.platform.set_maximized(2, true);
    t.wm.refresh();
    t.expect("1", "h_tiles[1]").expect_focus(2);
    assert_eq!(t.out("list-windows --focused --format %{window-layout}"), "macos_native_fullscreen");
    t.press("macos-native-fullscreen off").expect("1", "h_tiles[1, 2]");
}

#[test]
fn new_window_tiles_maximized_ones() {
    let mut t = new();
    t.open(1, "a.exe").open(2, "b.exe");
    t.wm.ignored_maximize.clear();
    t.wm.platform.set_maximized(1, true);
    t.os.0.borrow_mut().native.insert(2, NativeState::Fullscreen);
    t.wm.refresh();
    t.expect("1", "h_tiles[]");
    t.open(3, "c.exe").expect("1", "h_tiles[1, 3]");
    assert_eq!(t.os.rect_of(1), Rect::new(0.0, 0.0, 960.0, 1080.0));
    // The fullscreen video is still there
    assert_eq!(t.out("list-windows --all --format %{window-layout}"), "h_tiles\nmacos_native_fullscreen\nh_tiles");
}

#[test]
fn maximized_floating_window_stays_floating() {
    let mut t = new();
    t.open(1, "a.exe").press("layout floating");
    t.wm.ignored_maximize.clear();
    t.wm.platform.set_maximized(1, true);
    t.wm.refresh();
    t.open(2, "b.exe").expect("1", "h_tiles[2]");
}

#[test]
fn window_detected_while_fullscreen_is_not_a_dialog() {
    let mut t = new();
    t.os.add_window(1, "a.exe");
    t.os.0.borrow_mut().windows[0].kind = WindowKind::Dialog;
    t.os.0.borrow_mut().native.insert(1, NativeState::Fullscreen);
    t.wm.refresh();
    t.expect("1", "h_tiles[]");
    t.os.0.borrow_mut().windows[0].kind = WindowKind::Normal;
    t.os.0.borrow_mut().native.clear();
    t.wm.refresh();
    t.expect("1", "h_tiles[1]");
}

#[test]
fn fullscreen() {
    let mut t = new();
    t.wm.config.gaps.left = Dynamic::Constant(20);
    t.open(1, "a.exe").open(2, "b.exe").press("fullscreen --no-outer-gaps");
    assert_eq!(t.os.rect_of(2), Rect::new(0.0, 0.0, 1920.0, 1080.0));
    assert_eq!(t.wm.tray_text(), "[1]");
    t.press("focus left");
    assert_eq!(t.os.rect_of(2).w, 950.0);
}

#[test]
fn accordion() {
    let mut t = new();
    t.wm.config.accordion_padding = 30;
    t.open(1, "a.exe").open(2, "b.exe").open(3, "c.exe").press("layout h_accordion");
    let rects = |t: &Test| [1, 2, 3].map(|x| (t.os.rect_of(x).x, t.os.rect_of(x).w));
    assert_eq!(rects(&t), [(0.0, 1890.0), (0.0, 1860.0), (30.0, 1890.0)]);
    t.press("focus left");
    assert_eq!(rects(&t), [(0.0, 1890.0), (30.0, 1860.0), (30.0, 1890.0)]);
}

fn callbacks(t: &mut Test, toml: &str) {
    let parsed = parse_config(toml);
    assert_eq!(parsed.errors, Vec::<String>::new());
    t.wm.config.on_window_detected = parsed.config.on_window_detected;
}

#[test]
fn on_window_detected() {
    let mut t = new();
    callbacks(
        &mut t,
        "[[on-window-detected]]
        if.app-id = 'float.exe'
        run = 'layout floating'
        [[on-window-detected]]
        if.app-id = 'mail.exe'
        run = 'move-node-to-workspace M'",
    );
    t.open(1, "a.exe").open(2, "float.exe").expect("1", "h_tiles[1]").expect_focus(2);
    // Windows focuses the window of the launched app, but nospace stays on the workspace
    t.open(3, "mail.exe").expect_workspace("1").expect("M", "h_tiles[3]");
    assert_eq!((t.hidden(), t.foreground()), (vec![3], Some(2)));
}

#[test]
fn launch_on_the_source_workspace() {
    let mut t = new();
    t.press("exec-and-forget --new-window term.exe term").press("workspace 2");
    // Changing the focus cancels the launch
    t.open(1, "term.exe").expect("2", "h_tiles[1]");
    t.press("workspace 3").press("exec-and-forget --new-window term.exe term");
    // The old window gets focused, and then the new one appears
    t.os.0.borrow_mut().foreground = Some(1);
    t.wm.refresh();
    t.expect_workspace("3");
    t.open(2, "term.exe").expect_workspace("3").expect("3", "h_tiles[2]").expect_focus(2);
}

#[test]
fn reappeared_windows_get_their_places_back() {
    let mut t = new();
    t.open(1, "a.exe").open(2, "b.exe").open(3, "c.exe").press("join-with left").press("workspace 2").open(4, "d.exe");
    let windows = std::mem::take(&mut t.os.0.borrow_mut().windows);
    t.wm.refresh();
    t.expect("1", "h_tiles[]");
    t.os.0.borrow_mut().windows = windows;
    t.wm.refresh();
    t.expect("1", "h_tiles[1, v_tiles[2, 3]]").expect("2", "h_tiles[4]");
}

#[test]
fn restart() {
    let mut t = new();
    t.open(1, "a.exe").open(2, "b.exe").press("layout v_tiles").press("workspace 2").open(3, "c.exe").open(4, "d.exe");
    t.press("layout floating");
    let state = serde_json::to_string(&t.wm.persistent_state("session")).unwrap();
    t.os.0.borrow_mut().windows.retain(|x| x.id != 3);

    let start = |os: &Fake, session: &str| {
        let mut t = Test { wm: Wm::new(Box::new(os.clone()), test_config()), os: os.clone() };
        t.wm.init_workspaces();
        t.wm.startup(serde_json::from_str(&state).ok(), session);
        t
    };
    let mut t2 = start(&t.os, "session");
    t2.expect("1", "v_tiles[1, 2]").expect_workspace("2").expect_focus(4);
    assert!(t2.wm.tree.is_floating(t2.wm.window_node(4).unwrap()));
    // After a reboot, the window ids mean nothing
    start(&t.os, "other").expect("1", "h_tiles[1, 2, 4]");
}

#[test]
fn drag_with_the_mouse() {
    let mut t = new();
    t.open(1, "a.exe").open(2, "b.exe");
    // Move the first window over the second one
    t.os.0.borrow_mut().cursor = Point { x: 1500.0, y: 500.0 };
    t.wm.begin_drag(1);
    t.wm.platform.set_rect(1, Rect::new(1000.0, 100.0, 960.0, 1080.0));
    assert!(t.wm.continue_drag());
    t.wm.end_drag();
    t.expect("1", "h_tiles[2, 1]");
    assert_eq!(t.os.rect_of(1), Rect::new(960.0, 0.0, 960.0, 1080.0));
    // Resize
    t.wm.begin_drag(1);
    t.wm.platform.set_rect(1, Rect::new(760.0, 0.0, 1160.0, 1080.0));
    assert!(t.wm.continue_drag());
    t.wm.end_drag();
    assert_eq!((t.os.rect_of(2).w, t.os.rect_of(1).w), (760.0, 1160.0));
}

#[test]
fn enable_command() {
    let mut t = new();
    t.open(1, "a.exe").press("workspace 2").press("enable off");
    assert_eq!((t.hidden(), t.wm.mode.clone()), (vec![], None));
    assert_eq!(t.wm.tray_text(), "nospace is disabled");
    t.press("enable on").expect_workspace("2");
    assert_eq!(t.hidden(), [1]);
}

#[test]
fn queries() {
    let mut t = two_monitors();
    t.layout("1", "h_tiles[1, 2*]").ok("true");
    assert_eq!(t.out("list-workspaces --all"), "1\n2");
    assert_eq!(t.out("list-workspaces --monitor focused --empty no"), "1");
    assert_eq!(t.out("list-windows --all --count"), "2");
    assert_eq!(t.out("list-monitors"), "1 | left\n2 | right");
    assert_eq!(t.out("list-windows --workspace 1 --format '%{window-id}%{right-padding} | %{app-name}'"), "1 | App\n2 | App");
    let json = "[\n  {\n    \"window-id\" : 2,\n    \"workspace\" : \"1\"\n  }\n]";
    assert_eq!(t.out("list-windows --focused --json --format '%{workspace} %{window-id}'"), json);
    assert_eq!(t.out("echo -- %{window-id} | echo -- b; echo -- c && echo -- d"), "b\nc\nd");
    assert_eq!(t.run("test %{window-id} = 2"), 0);
    assert_eq!(t.run("test %{window-id} = 3"), 1);
    assert_eq!(t.run("test %{app-name} '~=' '^ap'"), 0);
    assert_eq!(t.run("test %{window-id} '~=' 2"), 2);
    assert_eq!(t.out("list-modes --current"), "main");
    assert_eq!(t.wm.tray_text(), "*1 │ 2");
    t.ok("workspace empty");
    assert_eq!(t.run_with("echo -- %{window-id}", "").stderr, ["No window is focused"]);
}

#[test]
fn modes_and_bindings() {
    let mut t = new();
    t.wm.config = Config::built_in();
    t.wm.trigger_binding(&binding_id(&t, "main", "win-3"));
    t.expect_workspace("3").ok("mode service");
    assert_eq!(t.wm.tray_text(), "(S) 3");
    assert_eq!(t.run("trigger-binding --mode main win-4"), 0);
    t.expect_workspace("4");
    assert_eq!(t.out("config --get mode.main.binding.win-3"), "workspace 3");
    let names: Vec<_> = t.os.0.borrow().events.iter().filter_map(|x| x.get("_event").cloned()).collect();
    assert!(names.is_empty(), "the platform adds the names");
}

fn binding_id(t: &Test, mode: &str, notation: &str) -> String {
    t.wm.config.modes[mode].iter().find(|x| x.1.notation == notation).unwrap().0.clone()
}
