# nospace

<img src="./resources/Assets.xcassets/AppIcon.appiconset/icon.png" width="40%" align="right">

nospace is an i3-like tiling window manager for macOS. It's a fork of
[AeroSpace](https://github.com/nikitabobko/AeroSpace), with its own app, CLI, config file and socket, so the two can be
installed side by side.

- [Capabilities](#capabilities)
- [Installation](#installation)
- [Commands](#commands)
- [Configuration](#configuration)
- [Files](#files)
- [Development](#development)

## Capabilities

**Tiling**
- Windows are tiled in a tree of containers. Every container has a layout (`tiles` or `accordion`) and an orientation
  (horizontal or vertical): `h_tiles`, `v_tiles`, `h_accordion`, `v_accordion`
- Accordion stacks windows on top of each other, with paddings that show the windows behind
- The tree is normalized: containers with a single child are flattened, and nested containers get the opposite
  orientation of their parent. Both can be turned off
- Floating windows. `focus` treats them as part of the tree: a floating window belongs to the smallest container that
  contains its center
- Dialogs are detected (by the accessibility API and by heuristics) and float by default
- macOS fullscreen, minimized windows and windows of hidden apps are kept out of the tiling layout

**Workspaces**
- Virtual workspaces of its own instead of macOS Spaces: windows of invisible workspaces are moved out of sight into a
  screen corner. Switching is instant, without animations, and doesn't require disabling SIP
- Workspaces have arbitrary names. They are created on demand and removed once empty, unless they are persistent
- Apps can be assigned to workspaces: their new windows are moved there, and you stay on the focused workspace. A rule
  can switch to the window's workspace instead
- All windows of a workspace can be moved to another workspace at once, keeping their layout
- Switching to an empty workspace brings it to the focused monitor, even if it's visible on another monitor. A workspace
  with windows is focused where it is

**Multiple monitors**
- One shared pool of workspaces. Every monitor shows one workspace, and every workspace belongs to a monitor
- Workspaces can be force-assigned to monitors by monitor patterns
- Monitors are identified by their display UUID, not by their position. Workspaces stay on their monitor when displays
  are connected, disconnected or rearranged, and come back once a disconnected monitor is reconnected
- Workspaces of a disconnected monitor that the display setup doesn't place elsewhere go to the biggest monitor of the
  same orientation (wide or vertical). If there is no such monitor, they go to the biggest monitor
- The workspace-to-monitor assignment is remembered for every display setup (e.g. "the laptop alone", "the laptop and two
  external monitors") and restored once the setup is active again
- A display setup that has never been active before (e.g. a new desk) gets the assignment of the most similar remembered
  one. Monitors are paired by orientation and resolution rather than by position: the vertical monitor of the new desk
  gets the workspaces of the vertical monitor of the old desk, wherever it's placed. A remembered setup that would leave
  a connected monitor without workspaces is the last resort
- When a workspace is displayed on a monitor of the other orientation (wide vs. vertical), its layout is transposed:
  windows side by side get stacked top to bottom in the same order, and vice versa. Only wide vs. vertical matters, so
  16:10 -> 16:9 changes nothing. A layout that already fits the new monitor is left alone

**Restarts and crashes**
- The window layout is saved to disk and restored after a restart or a crash (within the same boot session)
- Broken internal state is repaired and logged instead of crashing

**Keyboard and CLI**
- Key bindings, binding modes (as in i3), keyboard layout presets and custom key names
- Everything is a [command](#commands). Commands run from key bindings, callbacks or the `nospace` CLI
- Shell-like syntax to combine commands: `;`, `||`, `&&`, `|` and parentheses. `&&` binds tighter than `||`, `|` acts
  like `set -o pipefail`
- Query commands (`list-windows`, `list-workspaces`, `list-monitors`, `list-apps`) with custom output formats, JSON
  output and counting
- Callbacks for new windows, focus changes, workspace changes, mode changes and startup
- Subscriptions to events over the socket, for status bars and scripts

**Menu bar**
- The menu bar icon shows the visible workspaces of all monitors and the binding mode (unless it's `main`), or whether
  nospace is paused or lacks the Accessibility permission
- The menu lists every window, grouped by workspace: an arrow marks the focused workspace, and clicking a window focuses
  it. It also has Enable/Disable, the config warnings and Quit

**Other**
- Plain text configuration (TOML), reloaded automatically when the file is saved
- Focus follows mouse (optional)
- Volume control, start at login, and turning off macOS "Hide application" (cmd-h)

## Installation

nospace is built from sources. It needs Xcode.

```
./install-nospace.sh
```

It installs `/Applications/nospace.app` and the CLI to `~/.local/bin/nospace`. It doesn't launch the app. Restart
nospace.app after every reinstall: the CLI and the app must be the same version.

The app is signed ad-hoc by default, and macOS asks for the Accessibility permission again after every reinstall. To
avoid that, create a self-signed code signing certificate (see
[dev-docs/development.md](./dev-docs/development.md#2-create-codesign-certificate)) and pass its name:

```
NOSPACE_CODESIGN_IDENTITY=nospace-cert ./install-nospace.sh
```

In a multi-monitor setup, arrange the monitors (System Settings -> Displays -> Arrange) so that every monitor has free
space at its bottom left or bottom right corner. Windows of invisible workspaces are hidden there, and otherwise parts
of them show up on the neighboring monitor.

Requirements: nospace runs on macOS 13+. Building it requires macOS 15+ and Xcode 26.6+ (Swift 6.4).

### Windows

[`windows/`](windows) is a separate implementation in Rust for Windows 10 and 11, with the same config, commands and
behavior. It needs [Rust](https://rustup.rs) and the MSVC build tools:

```powershell
powershell -ExecutionPolicy Bypass -File windows\install-nospace.ps1
```

It builds nospace, installs it to `%LOCALAPPDATA%\Programs\nospace`, adds the CLI to `PATH`, and (re)starts the app. Stop
it from the tray menu, or with `nospace-app --quit`. The config is `%USERPROFILE%\.nospace.toml`. App ids are lower-case
exe names (`firefox.exe`), and `cmd` (or `win`) is the Windows key. The default
bindings use the Windows key instead of `alt`, e.g. `win-1` switches to workspace 1. See [windows/FEATURES.md](windows/FEATURES.md) for the
differences.

## Commands

Run `nospace <command> --help` for the arguments of a command. `nospace --help` lists all of them.

**Focus and navigation**

| Command | |
|---|---|
| `focus` | Focus a window by direction (`left`, `down`, `up`, `right`), by DFS order or index, or by window id |
| `focus-back-and-forth` | Switch between the current and the previously focused window |
| `focus-monitor` | Focus a monitor by direction, by order or by pattern |
| `workspace` | Focus a workspace by name, or the next/previous one. With `--cycle-windows`, pressing the key of the focused workspace again cycles through its windows |
| `workspace-back-and-forth` | Switch between the current and the previously focused workspace |
| `move-mouse` | Move the mouse to the focused window or monitor |

**Moving windows and workspaces**

| Command | |
|---|---|
| `move` | Move the focused window in a direction |
| `swap` | Swap the focused window with another window |
| `join-with` | Put the focused window and its neighbor in a direction under a common container |
| `move-node-to-workspace` | Move the focused window to a workspace |
| `move-windows-to-workspace` | Move all windows of the focused workspace to another workspace, keeping their layout |
| `move-node-to-monitor` | Move the focused window to a monitor by direction, by order or by pattern |
| `move-workspace-to-monitor` | Move the focused workspace to a monitor by direction, by order or by pattern |
| `summon-workspace` | Move a workspace to the focused monitor |

**Layout and size**

| Command | |
|---|---|
| `layout` | Change the layout of the focused window's container: `tiles`, `accordion`, `horizontal`, `vertical`, `h_tiles`, `v_tiles`, `h_accordion`, `v_accordion`, `floating`, `tiling` |
| `split` | Split the focused window horizontally or vertically |
| `flatten-workspace-tree` | Flatten the tree of the focused workspace |
| `balance-sizes` | Give all windows of the focused workspace equal sizes |
| `resize` | Resize the focused window |
| `fullscreen` | Toggle fullscreen for the focused window (within nospace) |
| `macos-native-fullscreen` | Toggle macOS fullscreen for the focused window |
| `macos-native-minimize` | Minimize the focused window |

**Windows and apps**

| Command | |
|---|---|
| `close` | Close the focused window |
| `close-all-windows-but-current` | Close all windows of the focused workspace but the focused one |
| `exec-and-forget` | Run a shell command (in key bindings and callbacks only) |

**Querying**

| Command | |
|---|---|
| `list-windows` | Print the windows that satisfy the conditions |
| `list-workspaces` | Print the workspaces that satisfy the conditions |
| `list-monitors` | Print the monitors that satisfy the conditions |
| `list-apps` | Print the running apps that have a Dock icon |
| `list-modes` | Print the binding modes of the config |
| `list-exec-env-vars` | Print the environment variables that `exec-*` commands and callbacks run with |
| `config` | Query config options |
| `debug-windows` | Record accessibility debug information for bug reports |

**Scripting**

| Command | |
|---|---|
| `eval` | Run a string of commands combined with `;`, `\|\|`, `&&`, `\|` |
| `test`, `test-not` | Evaluate a condition (e.g. `test %{app-bundle-id} = com.apple.Safari`) |
| `true`, `false` | Succeed, fail |
| `echo` | Print the arguments and interpolation variables |
| `subscribe` | Receive events over the socket |
| `run-callback` | Run config callbacks on demand |
| `trigger-binding` | Trigger a key binding as if it was pressed |

**Control**

| Command | |
|---|---|
| `enable` | Turn window management on or off (`on`, `off`, `toggle`) |
| `mode` | Activate a binding mode |
| `reload-config` | Reload the config |
| `volume` | Change or mute the volume |

`--format` of the `list-*` commands, `test` and `echo` interpolate variables such as `%{window-id}`,
`%{window-title}`, `%{window-layout}`, `%{app-name}`, `%{app-bundle-id}`, `%{app-pid}`, `%{workspace}`,
`%{workspace-is-focused}`, `%{workspace-is-visible}`, `%{monitor-name}` and `%{monitor-is-main}`.

Most commands that act on a window or a workspace accept `--window-id <id>` and `--workspace <name>`. Without them, they
act on the window or workspace of the callback that runs them (`AEROSPACE_WINDOW_ID`, `AEROSPACE_WORKSPACE`), or on the
focused one.

## Configuration

The config is read from `~/.nospace.toml` or `$XDG_CONFIG_HOME/nospace/nospace.toml` (`~/.config/nospace/nospace.toml`
if `XDG_CONFIG_HOME` isn't set). Having both is an error. Without a config file, the
[default config](./docs/config-examples/default-config.toml) is used: copy it to start your own.

The defaults below apply when a key is omitted. Where the default config sets a different value, it's mentioned.

**General**

| Option | Default | |
|---|---|---|
| `config-version` | `1` | `2` (the default config) unlocks `persistent-workspaces` and makes its default empty. With `1`, persistent workspaces are inferred from the key bindings |
| `start-at-login` | `false` | Start nospace at login |
| `auto-reload-config` | `true` | Reload the config when the file is saved. Changing it takes effect after a manual `nospace reload-config` |
| `persistent-workspaces` | `[]` | Workspaces that are never removed, even when empty. The default config lists `1`-`9` and most letters |
| `automatically-unhide-macos-hidden-apps` | `false` | Unhide apps hidden with cmd-h, effectively turning macOS "Hide application" off |
| `show-empty-workspaces-in-menu` | `false` | List workspaces without windows in the menu bar menu. The focused workspace is always listed |
| `focus-follows-mouse.enabled` | `false` | Focus the window under the mouse |

**Layout**

| Option | Default | |
|---|---|---|
| `default-root-container-layout` | `'tiles'` | The layout of new workspaces: `tiles` or `accordion` |
| `default-root-container-orientation` | `'auto'` | The orientation of new workspaces: `horizontal`, `vertical` or `auto` (horizontal on wide monitors, vertical on tall ones) |
| `adapt-layout-to-monitor-orientation` | `true` | Transpose the layout of a workspace displayed on a monitor of the other orientation. A layout that already fits the new monitor is left alone |
| `enable-normalization-flatten-containers` | `true` | Flatten containers with a single child (the root container may keep a single window) |
| `enable-normalization-opposite-orientation-for-nested-containers` | `true` | Give nested containers the opposite orientation of their parent |
| `accordion-padding` | `30` | The padding of accordions, in points. `0` turns it off |
| `gaps.inner.horizontal`, `gaps.inner.vertical` | `0` | Gaps between windows |
| `gaps.outer.left`, `gaps.outer.bottom`, `gaps.outer.top`, `gaps.outer.right` | `0` | Gaps between windows and monitor edges |

A gap is a number, or a list of per-monitor values with a fallback at the end:
`gaps.outer.top = [{ monitor.main = 16 }, { monitor."dell" = 32 }, 24]` (monitor patterns are described below).

**Key bindings**

| Option | Default | |
|---|---|---|
| `mode.<name>.binding` | `{}` | The key bindings of a binding mode. `main` is the mode nospace starts in. The default config binds alt-based keys in `main` and declares a `service` mode |
| `key-mapping.preset` | `'qwerty'` | The keyboard layout of the bindings: `qwerty`, `dvorak` or `colemak` |
| `key-mapping.key-notation-to-key-code` | `{}` | Custom key names, e.g. `{ unicorn = 'u' }` makes `alt-unicorn` a valid binding |

```toml
[mode.main.binding]
    alt-1 = 'workspace 1'
    alt-shift-1 = 'move-node-to-workspace 1; workspace 1'
    alt-r = 'mode resize'

[mode.resize.binding]
    minus = 'resize smart -50'
    equal = 'resize smart +50'
    esc = 'mode main'
```

- Keys: `a`-`z`, `0`-`9`, `keypad0`-`keypad9`, `f1`-`f20`, `minus`, `equal`, `period`, `comma`, `slash`, `backslash`,
  `quote`, `semicolon`, `backtick`, `leftSquareBracket`, `rightSquareBracket`, `space`, `enter`, `esc`, `backspace`,
  `tab`, `pageUp`, `pageDown`, `home`, `end`, `forwardDelete`, `sectionSign`, `keypadClear`, `keypadDecimalMark`,
  `keypadDivide`, `keypadEnter`, `keypadEqual`, `keypadMinus`, `keypadMultiply`, `keypadPlus`, `left`, `down`, `up`,
  `right`
- Modifiers: `cmd`, `alt`, `ctrl`, `shift`
- A binding runs a command string (with the shell-like syntax) or a list of commands

**Callbacks**

| Option | Default | |
|---|---|---|
| `after-startup-command` | `[]` | Commands to run once nospace has started |
| `on-window-detected` | `[]` | Rules for new windows (see below) |
| `on-focus-changed` | `[]` | Commands to run when the focused window or workspace changes |
| `on-focused-monitor-changed` | `[]` | Commands to run when the focused monitor changes. The default config moves the mouse to the focused monitor: `['move-mouse monitor-lazy-center']` |
| `on-mode-changed` | `[]` | Commands to run when the binding mode changes |
| `exec-on-workspace-change` | `[]` | A process to run when the focused workspace changes, e.g. `['/bin/bash', '-c', 'sketchybar --trigger workspace_change']`. It gets `AEROSPACE_FOCUSED_WORKSPACE` and `AEROSPACE_PREV_WORKSPACE` |

`on-window-detected` is a list of rules, checked in order. The first rule whose `if` succeeds runs its `run` commands,
and the rest are skipped unless it sets `check-further-callbacks = true`. A rule without `if` always matches.

```toml
on-window-detected = [
    { if = 'test %{app-bundle-id} = com.spotify.client', run = 'move-node-to-workspace 1' },
    { if = 'test %{app-bundle-id} = com.jetbrains.pycharm', run = 'move-node-to-workspace --focus-follows-window E' },
    { if = 'test %{app-bundle-id} = com.apple.systempreferences', run = ['layout floating', 'move-node-to-workspace S'] },
]
```

macOS focuses the window of a just launched app, but a window that a rule moves to another workspace doesn't take the
focus: you stay on the focused workspace (Spotify above). With `--focus-follows-window`, the focus follows the window to
its workspace (PyCharm above). `nospace list-apps` shows the bundle ids of the running apps.

The older `if.app-id = '...'`, `if.app-name-regex-substring`, `if.window-title-regex-substring`, `if.workspace` and
`if.during-aerospace-startup` keys are still supported. Callbacks run with `AEROSPACE_WINDOW_ID` (or
`AEROSPACE_WORKSPACE` when an empty workspace is focused) set to their target, and commands in them act on that target.

**Monitors**

| Option | Default | |
|---|---|---|
| `workspace-to-monitor-force-assignment` | `{}` | Pin workspaces to monitors. A pinned workspace always appears on its monitor and can't be moved |

```toml
[workspace-to-monitor-force-assignment]
    1 = 1                            # The 1st monitor from the left
    2 = 'main'                       # The main monitor (System Settings -> Displays -> Use as)
    3 = 'secondary'                  # The other monitor, when there are two
    4 = 'built-in'                   # Case insensitive regex substring of the monitor name
    5 = ['secondary', 'dell']        # The first matching pattern wins
```

**exec**

| Option | Default | |
|---|---|---|
| `exec.inherit-env-vars` | `true` | Run `exec-*` commands and callbacks with the environment of nospace.app |
| `exec.env-vars` | `{ PATH = '/opt/homebrew/bin:/opt/homebrew/sbin:${PATH}' }` | Environment variables to set or override. `${VAR}` is substituted. The default adds Homebrew to `PATH`, since macOS apps don't have it |

**Deprecated**

`after-login-command` (use `start-at-login` and `after-startup-command`), `indent-for-nested-containers-with-the-same-orientation`
and `non-empty-workspaces-root-containers-layout-on-startup` have no effect. Values other than their no-op ones (`[]`,
`'smart'`) are rejected with an error, so drop them from your config.

## Files

| Path | |
|---|---|
| `~/.nospace.toml`, `~/.config/nospace/nospace.toml` | Config |
| `~/Library/Application Support/nospace/state.json` | The saved window layout, workspace-to-monitor assignments and monitor profiles |
| `~/Library/Logs/nospace/recovered-bugs.log` | Repaired internal errors |
| `/tmp/alexyavo.nospace-$USER.sock` | The socket that the CLI talks to |

nospace.app accepts `--config-path <path>` to use another config file, and `--read-only` to run without managing
windows (for `debug-windows` and other queries).

## Development

How to set up the project, build it and run the tests: [dev-docs/development.md](./dev-docs/development.md)

Upstream changes are merged from the `upstream` remote. Code identifiers keep their upstream names to keep the merges
simple.

## License

MIT. See [LICENSE.txt](./LICENSE.txt).
