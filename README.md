# nospace

<img src="./resources/Assets.xcassets/AppIcon.appiconset/icon.png" width="40%" align="right">

nospace is a personal fork of [AeroSpace](https://github.com/nikitabobko/AeroSpace), an i3-like tiling window manager
for macOS. It has a different name, app, CLI and config file, so it can be installed next to AeroSpace.

Commands and the config format are the same as in AeroSpace, so the AeroSpace docs apply:
- [Guide](https://nikitabobko.github.io/AeroSpace/guide)
- [Commands](https://nikitabobko.github.io/AeroSpace/commands) (run them with `nospace` instead of `aerospace`)
- [Goodies](https://nikitabobko.github.io/AeroSpace/goodies)

## Differences from AeroSpace

**Multiple monitors and restarts**
- Monitors are identified by their display UUID instead of by their position. Workspaces stay on their monitor when
  displays are connected, disconnected or rearranged
- The workspace-to-monitor assignment is remembered for every display setup (e.g. "the laptop alone", "the laptop and
  two external monitors") and restored once the setup is active again
- A display setup that has never been active before (e.g. a new desk) gets the assignment of the most similar remembered
  one. Monitors are paired by orientation and resolution rather than by position: the vertical monitor of the new desk
  gets the workspaces of the vertical monitor of the old desk, wherever it's placed
- When a workspace is displayed on a monitor of the other orientation (wide vs. vertical), its layout is transposed:
  windows side by side get stacked top to bottom in the same order, and vice versa. The exact aspect ratio doesn't
  matter, so moving between 16:10 and 16:9 monitors changes nothing. A layout that already fits the new monitor is left
  alone. `adapt-layout-to-monitor-orientation = false` turns it off
- The window layout is saved to disk and restored after a restart or a crash
- Broken internal state is repaired and logged (`~/Library/Logs/nospace/recovered-bugs.log`) instead of crashing

**Menu bar menu**
- Lists every window, grouped by workspace. Click a window to focus it. An arrow marks the focused workspace
- `show-empty-workspaces-in-menu = true` lists workspaces without windows too
- No version line, sponsorship button or experimental menu bar styles

**Config**
- `auto-reload-config` is `true` by default

**Side by side with AeroSpace**

|           | AeroSpace                     | nospace                                                      |
|-----------|-------------------------------|--------------------------------------------------------------|
| App       | `/Applications/AeroSpace.app` | `/Applications/nospace.app`                                  |
| Bundle id | `bobko.aerospace`             | `alexyavo.nospace`                                           |
| CLI       | `aerospace`                   | `nospace`                                                    |
| Config    | `~/.aerospace.toml`           | `~/.nospace.toml` or `$XDG_CONFIG_HOME/nospace/nospace.toml` |

The Accessibility permission and the login item are separate too.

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

In multi-monitor setup please make sure that monitors
[are properly arranged](https://nikitabobko.github.io/AeroSpace/guide#proper-monitor-arrangement).

## Key features (inherited from AeroSpace)

- Tiling window manager based on a [tree paradigm](https://nikitabobko.github.io/AeroSpace/guide#tree)
- [i3](https://i3wm.org/) inspired
- Fast workspaces switching without animations and without the necessity to disable SIP
- [Own emulation of virtual workspaces](https://nikitabobko.github.io/AeroSpace/guide#emulation-of-virtual-workspaces)
  instead of native macOS Spaces
- Plain text configuration (dotfiles friendly). See:
  [default-config.toml](./docs/config-examples/default-config.toml)
- CLI first
- Doesn't require disabling SIP (System Integrity Protection)
- [Proper multi-monitor support](https://nikitabobko.github.io/AeroSpace/guide#multiple-monitors) (i3-like paradigm)

## macOS compatibility

* nospace runs on: macOS 13+
* Building from sources is supported on: macOS 15+ (Requires: Swift 6.4, Xcode 26.6+)

## Development

Upstream changes are merged from [nikitabobko/AeroSpace](https://github.com/nikitabobko/AeroSpace) (the `upstream`
remote). Code identifiers (`aeroSpaceAppId`, the `AeroSpace` scheme and target...) keep their AeroSpace names to keep
the merges simple.

How to set up the project, build it and run the tests: [dev-docs/development.md](./dev-docs/development.md)

## Credits and license

AeroSpace is made by [Nikita Bobko](https://github.com/nikitabobko) and
[contributors](https://github.com/nikitabobko/AeroSpace/graphs/contributors). If you find it useful,
[consider sponsoring AeroSpace](https://github.com/sponsors/nikitabobko#sponsors).

MIT license, same as AeroSpace. See [LICENSE.txt](./LICENSE.txt).
