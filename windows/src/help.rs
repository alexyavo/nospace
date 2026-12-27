//! The usage texts of the macOS version (Sources/Common/cmdHelpGenerated.swift), adjusted to Windows

pub fn help(command: &str) -> &'static str {
    match command {
        "balance-sizes" => r#"USAGE: balance-sizes [-h|--help] [--workspace <workspace>]"#,
        "close-all-windows-but-current" => r#"USAGE: close-all-windows-but-current [-h|--help] [--quit-if-last-window]"#,
        "close" => r#"USAGE: close [-h|--help] [--quit-if-last-window] [--window-id <window-id>]"#,
        "config" => r#"USAGE: config [-h|--help] --get <name> [--json] [--keys]
   OR: config [-h|--help] --major-keys
   OR: config [-h|--help] --all-keys
   OR: config [-h|--help] --config-path"#,
        "debug-windows" => r#"USAGE: debug-windows [-h|--help] [--window-id <window-id>]"#,
        "echo" => r#"USAGE: echo [-h|--help] [--stderr] [--window-id <window-id>] -- <string>..."#,
        "enable" => r#"USAGE: enable [-h|--help] toggle
   OR: enable [-h|--help] on [--fail-if-noop]
   OR: enable [-h|--help] off [--fail-if-noop]"#,
        "eval" => r#"USAGE: eval [-h|--help] [--stdin] [--] <aerospace-shell-expr>"#,
        "exec-and-forget" => r#"USAGE: exec-and-forget <cmd-script>
   OR: exec-and-forget --new-window <app-bundle-id> <cmd-script>"#,
        "false" => r#"USAGE: false [-h|--help]"#,
        "flatten-workspace-tree" => r#"USAGE: flatten-workspace-tree [-h|--help] [--workspace <workspace>]"#,
        "focus-back-and-forth" => r#"USAGE: focus-back-and-forth [-h|--help]"#,
        "focus-monitor" => r#"USAGE: focus-monitor [-h|--help] [--wrap-around] (left|down|up|right)
   OR: focus-monitor [-h|--help] [--wrap-around] (next|prev)
   OR: focus-monitor [-h|--help] [--] <monitor-pattern>..."#,
        "focus" => r#"USAGE: focus [-h|--help] [--ignore-floating] [--wrap-around]
             [--boundaries <boundary>] [--boundaries-action <action>]
             [--fail-if-fullscreen] [--fail-if-macos-native-fullscreen]
             (left|down|up|right)
   OR: focus [-h|--help] [--ignore-floating] [--wrap-around]
             [--boundaries <boundary>] [--boundaries-action <action>]
             (dfs-next|dfs-prev)
   OR: focus [-h|--help] --window-id <window-id>
   OR: focus [-h|--help] --dfs-index <dfs-index>"#,
        "fullscreen" => r#"USAGE: fullscreen [-h|--help]     [--window-id <window-id>] [--no-outer-gaps]
   OR: fullscreen [-h|--help] on  [--window-id <window-id>] [--no-outer-gaps] [--fail-if-noop]
   OR: fullscreen [-h|--help] off [--window-id <window-id>] [--fail-if-noop]"#,
        "join-with" => r#"USAGE: join-with [-h|--help] [--window-id <window-id>] (left|down|up|right)"#,
        "layout" => r#"USAGE: layout [-h|--help] [--window-id <window-id>|--workspace <workspace>]
              [--root] [--fail-if-noop]
              (<target-layout>)...
   OR: layout [-h|--help] --for-next-detected-window (tiling|floating)"#,
        "list-apps" => r#"USAGE: list-apps [-h|--help] [--macos-native-hidden [no]] [--format <output-format>] [--count] [--json]"#,
        "list-exec-env-vars" => r#"USAGE: list-exec-env-vars [-h|--help]"#,
        "list-modes" => r#"USAGE: list-modes [-h|--help] [--current] [--count] [--json]"#,
        "list-monitors" => r#"USAGE: list-monitors [-h|--help] [--focused [no]] [--mouse [no]] [--format <output-format>] [--count] [--json]"#,
        "list-windows" => r#"USAGE: list-windows [-h|--help] (--workspace <workspace>...|--monitor <monitor>...)
                    [--monitor <monitor>...] [--workspace <workspace>...]
                    [--pid <pid>] [--app-bundle-id <app-bundle-id>] [--format <output-format>]
                    [--count] [--json]
   OR: list-windows [-h|--help] --all [--format <output-format>] [--count] [--json]
   OR: list-windows [-h|--help] --focused [--format <output-format>] [--count] [--json]"#,
        "list-workspaces" => r#"USAGE: list-workspaces [-h|--help] --monitor <monitor>... [--visible [no]] [--empty [no]] [--format <output-format>] [--count] [--json]
   OR: list-workspaces [-h|--help] --all [--format <output-format>] [--count] [--json]
   OR: list-workspaces [-h|--help] --focused [--format <output-format>] [--count] [--json]"#,
        "macos-native-fullscreen" => r#"USAGE: macos-native-fullscreen [-h|--help] [--window-id <window-id>]
   OR: macos-native-fullscreen [-h|--help] [--window-id <window-id>] [--fail-if-noop] on
   OR: macos-native-fullscreen [-h|--help] [--window-id <window-id>] [--fail-if-noop] off"#,
        "macos-native-minimize" => r#"USAGE: macos-native-minimize [-h|--help] [--window-id <window-id>]"#,
        "mode" => r#"USAGE: mode [-h|--help] [--] <binding-mode>"#,
        "move-mouse" => r#"USAGE: move-mouse [-h|--help] [--fail-if-noop] <mouse-position>"#,
        "move-node-to-monitor" => r#"USAGE: move-node-to-monitor [-h|--help] [--window-id <window-id>] [--focus-follows-window]
                            [--wrap-around] (left|down|up|right|next|prev)
   OR: move-node-to-monitor [-h|--help] [--window-id <window-id>] [--focus-follows-window]
                            [--fail-if-noop] [--] <monitor-pattern>..."#,
        "move-node-to-workspace" => r#"USAGE: move-node-to-workspace [-h|--help] [--focus-follows-window] [--wrap-around]
                              [--stdin|--no-stdin]
                              (next|prev)
   OR: move-node-to-workspace [-h|--help] [--focus-follows-window] [--fail-if-noop]
                              [--window-id <window-id>] [--] <workspace-name>"#,
        "move-windows-to-workspace" => r#"USAGE: move-windows-to-workspace [-h|--help] [--focus-follows-window] [--fail-if-noop]
                                 [--workspace <workspace>] [--] <workspace-name>"#,
        "move-workspace-to-monitor" => r#"USAGE: move-workspace-to-monitor [-h|--help] [--workspace <workspace>] [--wrap-around] (left|down|up|right)
   OR: move-workspace-to-monitor [-h|--help] [--workspace <workspace>] [--wrap-around] (next|prev)
   OR: move-workspace-to-monitor [-h|--help] [--workspace <workspace>] [--] <monitor-pattern>..."#,
        "move" => r#"USAGE: move [-h|--help] [--window-id <window-id>] [--boundaries <boundary>]
            [--boundaries-action <boundary-action>] [--fail-if-fullscreen]
            [--fail-if-macos-native-fullscreen] (left|down|up|right)"#,
        "reload-config" => r#"USAGE: reload-config [-h|--help] [--no-gui] [--dry-run] [--warnings-as-errors]"#,
        "resize" => r#"USAGE: resize [-h|--help] [--window-id <window-id>] (smart|smart-opposite|width|height) [+|-]<number>"#,
        "run-callback" => r#"USAGE: run-callback [-h|--help] [--for-every-window|--window-id <window-id>] on-window-detected
   OR: run-callback [-h|--help] (on-focus-changed|on-focused-monitor-changed)"#,
        "split" => r#"USAGE: split [-h|--help] [--window-id <window-id>] (horizontal|vertical|opposite)"#,
        "subscribe" => r#"USAGE: subscribe [-h|--help] [--all] [--no-send-initial] [<event>...]"#,
        "summon-workspace" => r#"USAGE: summon-workspace [-h|--help] [--fail-if-noop] [--] <workspace>"#,
        "swap" => r#"USAGE: swap [-h|--help] [--window-id <window-id>] [--swap-focus]
            [--wrap-around] (left|down|up|right|dfs-next|dfs-prev)"#,
        "test-not" => r#"USAGE: test-not [-h|--help] <lhs> = <rhs>
   OR: test-not [-h|--help] <lhs> ~= <rhs>"#,
        "test" => r#"USAGE: test [-h|--help] <lhs> = <rhs>
   OR: test [-h|--help] <lhs> ~= <rhs>"#,
        "trigger-binding" => r#"USAGE: trigger-binding [-h|--help] --mode <mode-id> [--] <binding>"#,
        "true" => r#"USAGE: true [-h|--help]"#,
        "volume" => r#"USAGE: volume [-h|--help] (up|down) [--no-gui]
   OR: volume [-h|--help] (mute-toggle|mute-off|mute-on) [--no-gui]
   OR: volume [-h|--help] set <number> [--no-gui]"#,
        "workspace-back-and-forth" => r#"USAGE: workspace-back-and-forth [-h|--help]"#,
        "workspace" => r#"USAGE: workspace [-h|--help] [--auto-back-and-forth] [--cycle-windows] [--fail-if-noop] [--] <workspace-name>
   OR: workspace [-h|--help] [--wrap-around] [--stdin|--no-stdin] (next|prev)"#,
        _ => "",
    }
}

pub const SUBCOMMANDS: &[(&str, &str)] = &[
    ("balance-sizes", "Balance sizes of all windows in the current workspace"),
    ("close-all-windows-but-current", "On the focused workspace, close all windows but current"),
    ("close", "Close the focused window"),
    ("config", "Query nospace config options"),
    ("debug-windows", "Print how nospace sees windows, to create bug reports"),
    ("echo", "Print arguments and interpolation variables to stdout"),
    ("enable", "Temporarily disable window management"),
    ("eval", "Send multiple commands to nospace at once"),
    ("exec-and-forget", "Run a shell command (only in the config)"),
    ("false", "Return false value"),
    ("flatten-workspace-tree", "Flatten the tree of the focused workspace"),
    ("focus-back-and-forth", "Switch between the current and previously focused elements back and forth"),
    ("focus-monitor", "Focus monitor by relative direction, by order, or by pattern"),
    ("focus", "Set focus to a window."),
    ("fullscreen", "Toggle the fullscreen mode for the focused window"),
    ("join-with", "Put the focused window and the nearest node in the specified direction under a common parent container"),
    ("layout", "Change layout of the focused node to the given layout"),
    ("list-apps", "Print the list of applications that have windows"),
    ("list-exec-env-vars", "List environment variables that exec-* commands and callbacks are run with"),
    ("list-modes", "Print a list of modes currently specified in the configuration"),
    ("list-monitors", "Print monitors that satisfy conditions"),
    ("list-windows", "Print windows that satisfy conditions"),
    ("list-workspaces", "Print workspaces that satisfy conditions"),
    ("macos-native-fullscreen", "Maximize the focused window, or restore it"),
    ("macos-native-minimize", "Minimize focused window"),
    ("mode", "Activate the specified binding mode"),
    ("move-mouse", "Move mouse to the requested position"),
    ("move-node-to-monitor", "Move window to monitor targeted by relative direction, by order, or by pattern"),
    ("move-node-to-workspace", "Move the focused window to the specified workspace"),
    ("move-windows-to-workspace", "Move all windows of the focused workspace to the specified workspace"),
    ("move-workspace-to-monitor", "Move workspace to monitor targeted by relative direction, by order, or by pattern."),
    ("move", "Move the focused window in the given direction"),
    ("reload-config", "Reload currently active config"),
    ("resize", "Resize the focused window"),
    ("run-callback", "Run nospace config callbacks on demand"),
    ("split", "Split focused window"),
    ("subscribe", "Subscribe to nospace events and receive notifications via socket"),
    ("summon-workspace", "Move the requested workspace to the focused monitor."),
    ("swap", "Swaps the focused window with another window."),
    ("test-not", "Negative condition evaluation utility"),
    ("test", "Condition evaluation utility"),
    ("trigger-binding", "Trigger nospace binding as if it was pressed by user"),
    ("true", "Return true value"),
    ("volume", "Manipulate volume"),
    ("workspace-back-and-forth", "Switch between the focused workspace and previously focused workspace back and forth"),
    ("workspace", "Focus the specified workspace"),
];
