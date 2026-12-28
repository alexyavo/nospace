# nospace for Windows: decision and feature map

## Decision

**A parallel implementation in Rust, not a port of the Swift sources.**

| Question | Answer |
|---|---|
| Share the Swift code? | No. The model (`tree/`, `focus.swift`, `layout/`) is interleaved with AppKit, AX and `async` cancellation that only exists because AX calls are slow. Separating it would rewrite most files and break merges from `upstream` |
| What is shared? | The behavior: the same TOML config, commands, flags, error messages, exit codes, JSON socket messages and default config file. The Swift tests are the spec: the most important ones are ported to `src/wm_tests.rs` |
| Why Rust? | A low-level keyboard hook must answer in ~300 ms or Windows silently removes it, so GC pauses are a liability. Complete Win32 + COM bindings (`windows` crate), one static exe, no runtime to install. GlazeWM and komorebi, the two mature tiling WMs for Windows, are also written in it |
| Why not C#? | Works (FancyWM), but needs a runtime, and hooks + COM through P/Invoke are the hard part of the job |

GlazeWM (GPL-3), komorebi and FancyWM (source-available) were read as references for *techniques*. No code was copied: nospace is MIT.

## How Windows primitives replace the macOS ones

| nospace on macOS | Windows | Seen in |
|---|---|---|
| Accessibility permission | Not needed. Windows of elevated apps can't be managed by a non-elevated process (UIPI), they are ignored | all |
| AX window list, one thread per app | `EnumWindows` + style filters, one thread. Window calls are async (`SWP_ASYNCWINDOWPOS`, `ShowWindowAsync`, `PostMessage`), so a hung app can't block nospace | GlazeWM |
| AX notifications, NSWorkspace notifications | `SetWinEventHook`: show, hide, destroy, cloak, foreground, minimize, move/size, location change | all |
| `CGWindowID` | `HWND` (fits 32 bits) | all |
| Bundle id | Lower-case exe file name: `firefox.exe`. UWP apps are resolved through `ApplicationFrameHost.exe` to the real process | GlazeWM uses process names |
| Set position + size via AX | `SetWindowPos`, corrected by the invisible resize borders (`DWMWA_EXTENDED_FRAME_BOUNDS` vs. `GetWindowRect`) | GlazeWM, komorebi |
| Points | DPI-scaled pixels: gaps, accordion padding and `resize` amounts are multiplied by the monitor scale | GlazeWM |
| Hiding windows in a screen corner | **Cloaking** (`IApplicationView::SetCloak`): instant, nothing moves, the taskbar button stays. Fallback if the undocumented COM interface is missing: off-screen position | GlazeWM, komorebi |
| `NSRunningApplication.activate` + AXRaise | `SetForegroundWindow` after a no-op `SendInput`, which satisfies the foreground lock | GlazeWM, komorebi |
| Carbon hot keys | `WH_KEYBOARD_LL`. `RegisterHotKey` can't take `alt-tab` or `win-*`, and needs a registration per key per mode | GlazeWM |
| Unix socket | Named pipe `\\.\pipe\alexyavo.nospace-<user>`, the same JSON messages | - |
| NSScreen, display UUID | `EnumDisplayMonitors` + `QueryDisplayConfig`: friendly name, and the device path as the stable id | komorebi |
| Menu bar item | Tray icon that shows the workspace name, with the same menu | GlazeWM |

## Feature map

| Feature | Implementation | Parity |
|---|---|---|
| **Tiling tree**, `tiles`/`accordion`, orientations, weights, MRU | Same algorithms on an arena tree (`tree.rs`) | same |
| Normalizations (flatten, opposite orientation) | `tree.rs` | same |
| Gaps, per-monitor gaps, accordion padding | `layout.rs` | same, DPI-scaled |
| Transposing layouts for wide/tall monitors | `workspaces.rs` | same |
| Floating windows, seen as tiling by `focus` | `commands.rs` | same |
| Dialog detection | Style heuristics instead of AX: owner window, no resize border, no maximize box, topmost, `#32770` | equivalent |
| Workspaces, persistent workspaces, garbage collection | `workspaces.rs` | same |
| Workspace switching, back-and-forth, `--cycle-windows`, empty workspace comes to the focused monitor | `commands.rs` | same |
| Multi-monitor pool, force assignment, display setup memory, similar-setup matching | `workspaces.rs` | same |
| Focus model, focus back-and-forth, callbacks | `focus.rs` | same |
| Following native focus (taskbar, alt-tab, clicks) | `EVENT_SYSTEM_FOREGROUND` | same. Restoring the last window on app activation isn't needed: Windows activates windows, not apps |
| Focus on an empty workspace | The desktop gets the focus, so that keys don't go to a hidden window | Windows only |
| Native fullscreen | A maximized or a borderless fullscreen window | equivalent |
| Minimized windows | `IsIconic` + minimize events | same |
| Hidden apps (cmd-h) | Doesn't exist. `automatically-unhide-macos-hidden-apps` is accepted and has no effect | n/a |
| Move/resize with the mouse | `EVENT_SYSTEM_MOVESIZESTART/END` + location changes: live swap on drag, weights on resize | same |
| Focus follows mouse | Raw input + `WindowFromPoint` | same |
| `move-mouse` | `SetCursorPos` | same |
| Key bindings, modes, presets, custom key names | Hook matches physical keys by scan code, as macOS key codes do. `cmd` is the Windows key. The built-in config (`default-config.toml`) binds `win-…` where macOS has `alt-…`, except `win-l`. Swallowed `alt`/`win` combos send a dummy key so that menus and Start don't open | same |
| Shell syntax, `eval`, `test`, `echo`, formats, JSON | `shell.rs`, `format.rs` | same |
| All commands and flags | `args.rs`, `commands.rs` | same |
| `exec-and-forget`, `--new-window` | `cmd.exe /c`, without a console window | the shell differs |
| `exec-on-workspace-change`, `exec.env-vars` | `CreateProcess` | same |
| `volume` | `IAudioEndpointVolume` | no on-screen indicator |
| `subscribe` | Pipe, same events | same |
| Config location, auto reload, error messages | Same paths under `%USERPROFILE%` | same |
| State restored after restart/crash | `%LOCALAPPDATA%\nospace\state.json`, valid within a logon session. A watchdog process uncloaks windows if nospace dies | same + watchdog |
| Closed windows cache | Same | same |
| Menu: windows by workspace, enable/disable, warnings, quit | Tray menu | same |
| `start-at-login` | `HKCU\...\Run` | same |
| `debug-windows` | Dumps styles and the detection verdict | different output |

## Known limitations

- Windows of elevated apps are ignored, and hot keys don't work while such a window is focused. Windows doesn't let a
  regular process do that. Running nospace elevated isn't tested.
- `win-l` and `ctrl-alt-delete` are reserved by Windows.
- Windows that start maximized are tiled. Maximizing a window later makes it "native fullscreen": it leaves the tiling
  layout until it's restored, or until another window is opened on its workspace.
- Hiding relies on an undocumented COM interface of the shell. If it's gone in some Windows version, windows are moved
  off-screen instead.

## Development

- `cargo test` runs the model on a fake platform. It doesn't touch the desktop.
- `NOSPACE_ONLY_APP=test-window.exe` makes `nospace-app` manage only the windows of this app, with separate state and log
  (`%LOCALAPPDATA%\nospace-dev`). `cargo run --example test-window -- <title> [dialog] [min]` opens such windows. Quit the
  installed nospace first.
- `nospace-app --read-only` tracks the real windows without touching them.
- Log: `%LOCALAPPDATA%\nospace\nospace.log`.
