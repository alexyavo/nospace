# Making workspace switches independent of hidden windows

Status: proposal, 2026-11-01. Follows `2026-11-01/profiling-report.txt`, which left the
hidden-window requirement unmet. Numbers below come from
`2026-11-01/profiling/raw/*.json` (medians, 40 trials unless noted, same machine).

## What the evidence says

Two separate costs grow with the number of hidden windows. They need two separate fixes.

| Condition (same-app Z <-> Q) | geometry | first window moved |
| --- | ---: | ---: |
| Candidate, 9 windows | 28.4 ms | 17.4 ms |
| Candidate, +32 hidden windows in 1 workspace | 42.2 ms | 26.1 ms |
| Candidate, +32 hidden windows in 32 workspaces | 48.7 ms | 27.8 ms |
| Direct AX, NoSpace suspended, 9 windows (30 trials) | 20.9 ms | 15.8 ms |
| Direct AX, NoSpace suspended, +32 parked windows | 31.4 ms | 20.4 ms |
| Direct AX, NoSpace suspended, +32 windows natively hidden | 24.8 ms | 13.6 ms |

1. **The OS charges for every window that is on screen, even when it is parked off the edge.**
   With NoSpace suspended, the first AX write of a switch lands about 5 ms later and the
   switch completes about 10 ms later when 32 unrelated windows are parked in a corner.
   Hiding their app natively recovers most of that. NoSpace cannot code around this cost
   while the windows stay on screen.
2. **NoSpace still does per-hidden-window work after every switch.** The incremental scope
   keeps hidden windows out of the switch itself, but the full reconciliation that follows
   touches every hidden window: `hideInCorner` always issues a frame write, `normalizeLayoutReason`
   reads fullscreen and minimized state, the menu title refresh reads every title one second
   later, and `refreshAllAndGetAliveWindowIds` probes every known window. That is roughly five
   AX round trips per hidden window per switch. It shows up as CPU (43 ms to 52 ms per switch
   with 32 hidden windows) and, under bursts, as queued work ahead of the next switch's writes
   whenever a hidden window belongs to the destination app.

Only the second cost is deterministic and unit-testable. The first needs a different
visibility backend.

## Part A: zero per-hidden-window AX work in NoSpace

### A1. Acknowledged hiding instead of re-hiding

Give each `MacWindow` a hidden-frame state:

```
enum HiddenFrameState { case notHidden, writeInFlight(corner, expectedTopLeft, since: Date), hidden(corner) }
```

- `hideInCorner` returns immediately in `.hidden(sameCorner)` or `.writeInFlight`. It writes only
  from `.notHidden`, or when the corner for the monitor changed.
- Every window already subscribes to `kAXMovedNotification` (`movedObs`). On the AX thread,
  read the window's position in the callback (one round trip per real move, none per switch)
  and pass it along. On the main thread: if the state is `.writeInFlight` and the position
  matches the expected corner within one point, transition to `.hidden` and do **not** schedule
  a refresh, because this is our own echo. Any other move of a hidden window transitions to
  `.notHidden`, so the next reconciliation re-hides it exactly once.
- Mark `.notHidden` on everything that can invalidate a parked frame: display configuration
  change, config reload, app unhide, window deminiaturize, `enable` toggle, and when the
  workspace becomes visible.
- Apps that never acknowledge: treat `.writeInFlight` older than one second as unknown. The next
  reconciliation then reads the position once instead of writing blindly. This bounds the
  cost of misbehaving apps to one read per reconciliation instead of one write per refresh.
- Safety net: a slow verification pass (idle timer, about once a minute, or on app launch and
  termination) reads the positions of all hidden windows and repairs drift. This is the only
  place that may still visit every hidden window, and it is off the switch path.

Apply the same idea to visible windows: `lastAppliedLayoutPhysicalRect` already stores the
last frame. Skip the write when the computed frame equals it and no external move or resize
was observed since.

### A2. Reconciliation that visits only dirty windows

- `normalizeLayoutReason`: check fullscreen and minimized state only for windows of visible
  workspaces and for windows with a pending notification. A hidden window cannot enter
  fullscreen or get minimized without becoming visible or emitting a notification first.
- Menu titles: refresh titles of visible windows on the timer and of all windows only when the
  menu opens (`NSMenu.didBeginTrackingNotification` already does this). The menu is the sole
  consumer of titles.
- `refreshAllAndGetAliveWindowIds`: keep the per-app `windowsAttr` read (one call per app),
  drop the per-window `containingWindowId` probe from the frequent path and leave it to the slow
  verification pass. `kAXUIElementDestroyedNotification` is already subscribed per window.
  Cache `NSWorkspace.runningApplications` and update it from launch and terminate notifications
  to remove the Launch Services share from every refresh.

### A3. Acceptance for Part A, deterministic

`TestWindow.axWrites` now records every frame write a window would make. After A1:

- The existing control test `testFullRefreshControlRehidesEveryHiddenWindow` flips: a full
  refresh must make **zero** writes to windows that are already acknowledged as hidden.
- New: a hidden window that reports an external move (simulated notification) is re-hidden
  exactly once, and a window whose app never acknowledges is read once per reconciliation,
  never written repeatedly.
- New: with 1000 hidden windows across 500 workspaces, a scoped switch plus the following
  reconciliation performs writes only to source and destination windows, and the elapsed
  model-level time of the pair stays flat versus 10 hidden windows (XCTest `measure`).

## Part B: take hidden windows off screen for the OS

### B1. Native application hiding for apps with no visible managed window

When a switch leaves an application with zero managed windows on any monitor's active
workspace, call `NSRunningApplication.hide()` in addition to corner parking. When a workspace
that contains one of its windows becomes visible, apply frames first, then `unhide()`, then
raise and activate. Applying frames while the app is hidden also removes the brief flash of a
window at the corner that corner parking produces today.

Measured upside on this machine: the direct control dropped from 31.4 ms to 24.8 ms with the
fixture natively hidden, against 20.9 ms with the fixture closed. Expect the switch to get
within a few milliseconds of "the windows do not exist".

Rules that keep it safe:

- **Ownership.** Keep `managerHiddenApps: Set<pid_t>` for hides NoSpace performed. Every
  place that reads `nsApp.isHidden` as user intent must consult it: `GlobalObserver.onHideApp`,
  `normalizeLayoutReason` (`isMacosWindowOfHiddenApp` must not move manager-hidden windows to
  `macosHiddenAppsWindowsContainer`), and `automaticallyUnhideMacosHiddenApps`. A user Cmd-H on
  a visible app stays user-owned.
- **Never hide an app that has a visible managed window.** Apps split across visible and
  hidden workspaces keep corner parking for their hidden windows.
- **Cmd-Tab, Dock, or Stage Manager unhiding a manager-hidden app.** macOS unhides and
  activates it; `didUnhideApplicationNotification` and `didActivateApplicationNotification`
  already trigger the follow-native-focus path, which switches to the window's workspace with
  an optimistic pre-layout. Clear ownership on `didUnhide`. Verify that the window is laid out
  before it is drawn at the corner; if not, apply the frame in the unhide handler first.
- **Exit and crash.** Unhide every manager-hidden app in the termination handler next to
  `setAxFrameForTermination`. After a crash, apps stay hidden until the user activates them,
  which is the same class of damage as corner-parked windows after a crash today.
- **Opt-in first.** Ship behind `hide-inactive-apps = true` (default `false`) with a per-app
  exclusion list, like the existing Zoom special case. Flip the default only after the
  acceptance runs below pass on at least two machines and with Electron, Chromium, WezTerm,
  Finder, and a Catalyst app.
- **Exposé and Mission Control** will no longer show hidden-workspace windows of fully hidden
  apps. That is an improvement over showing corner-parked windows.

### B2. Windows of split apps

There is no public per-window hide on macOS. Options, in order of preference:

1. Accept the residual: Part A makes NoSpace's cost zero, and the OS cost applies only to
   hidden windows whose app also has a visible window. For most setups this is a handful of
   browser or terminal windows, not the whole hidden set.
2. Opportunistic hiding: the moment the last visible window of such an app leaves the screen
   (the user switched away), B1 applies. Users who keep one window of each app visible get no
   benefit, which is the honest limit.
3. Private SkyLight APIs (`CGSMoveWindowsToManagedSpace`, scripting additions) are rejected.
   They need SIP changes or injection, which this project does not do.

Shrinking parked windows to their minimum size to lower compositor cost is an experiment, not a
plan: it changes window size, which apps may react to, and the gain is unmeasured.

## Order of work and acceptance

1. A1, then A2, with the deterministic tests from A3. Measure with
   `script/perf/run_candidate.py --hidden-windows 32` and `--hidden-windows 128`, plus a run
   with the fixture windows inside the destination app (same AX thread), which the current
   fixture does not cover. Pass: CPU per switch within 3 ms of the 9-window control at 128
   hidden windows, and no AX write to a hidden window in an Instruments recording of 40
   switches.
2. B1 behind the flag. Measure the same runs plus `--pause-seconds 0.05` for bursts. Pass:
   geometry median within 5 ms and p95 within 10 ms of the 9-window control at 32 and 128
   hidden windows; switch-in latency for a one-window natively hidden app no worse than
   corner parking by more than 2 ms; every restoration check green.
3. Decide the default for `hide-inactive-apps` from those numbers, and record both the baseline
   and the result with `script/perf/summarize_runs.py` next to the existing ones.
