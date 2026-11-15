import Foundation

@MainActor private var lastKnownNativeFocusedWindowId: UInt32? = nil
@MainActor private var pendingAppFocusRestoration: AppFocusRestoration? = nil

private struct AppFocusRestoration {
    let windowId: UInt32
    let rejectedWindowId: UInt32
    let expiresAt: ContinuousClock.Instant
}

@MainActor func resetFocusCacheForTests() {
    lastKnownNativeFocusedWindowId = nil
    pendingAppFocusRestoration = nil
}

/// The data should flow (from nativeFocused to focused) and
///                      (from nativeFocused to lastKnownNativeFocusedWindowId)
/// Alternative names: takeFocusFromMacOs, syncFocusFromMacOs
@MainActor func updateFocusCache(_ nativeFocused: Window?, now: ContinuousClock.Instant = .now) {
    if nativeFocused?.parent is MacosPopupWindowsContainer {
        return
    }
    (nativeFocused?.app as? MacApp)?.lastNativeFocusedWindowId = nativeFocused?.windowId
    if let nativeFocused, shouldIgnoreFocusDuringWindowLaunch(nativeFocused, now: now) { return }
    if let pending = pendingAppFocusRestoration {
        // Raising the remembered window is asynchronous. Don't follow duplicate or empty reports while it
        // is queued. An explicit focus change, another window, or a timeout ends the correction.
        if now < pending.expiresAt,
           focus.windowOrNil?.windowId == pending.windowId,
           nativeFocused == nil || nativeFocused?.windowId == pending.rejectedWindowId
        {
            return
        }
        pendingAppFocusRestoration = nil
        lastKnownNativeFocusedWindowId = nil
    }
    if nativeFocused?.windowId != lastKnownNativeFocusedWindowId {
        if let nativeFocused { followNativeFocus(nativeFocused) }
        lastKnownNativeFocusedWindowId = nativeFocused?.windowId
    }
}

/// Windows that on-window-detected callbacks placed on a workspace other than the focused one, e.g. with
/// 'move-node-to-workspace' without '--focus-follows-window'. And when it happened
@MainActor var windowsPlacedAwayFromFocus: [UInt32: Date] = [:]
/// macOS focuses the window of a just launched app. It happens before or shortly after the window is detected
private let placedAwayFromFocusGracePeriod: TimeInterval = 3

@MainActor func rememberIfPlacedAwayFromFocus(_ window: Window) {
    // On startup, windows are placed on the workspaces of their monitors, rather than on the focused workspace
    if !isStartup && window.nodeWorkspace != focus.workspace {
        windowsPlacedAwayFromFocus[window.windowId] = .now
    }
}

@MainActor func followNativeFocus(_ nativeFocused: Window) {
    windowsPlacedAwayFromFocus = windowsPlacedAwayFromFocus.filter { $0.value.distance(to: .now) < placedAwayFromFocusGracePeriod }
    // Otherwise, launching an app would switch to the workspace that its window was placed on
    if windowsPlacedAwayFromFocus[nativeFocused.windowId] != nil && nativeFocused.nodeWorkspace != focus.workspace {
        focus.windowOrNil?.nativeFocus() // Give the focus back
    } else if let remembered = windowToRestoreOnAppActivation(nativeFocused), remembered.focusWindow() {
        pendingAppFocusRestoration = AppFocusRestoration(
            windowId: remembered.windowId,
            rejectedWindowId: nativeFocused.windowId,
            expiresAt: .now.advanced(by: .seconds(1)),
        )
        remembered.nativeFocus()
    } else {
        _ = nativeFocused.focusWindow()
    }
}

/// macOS can activate an app's window on the current monitor even though its last used window is still
/// visible on another monitor. Keep that window instead of revealing an unrelated hidden workspace.
@MainActor
private func windowToRestoreOnAppActivation(_ nativeFocused: Window) -> Window? {
    guard focus.windowOrNil?.app.pid != nativeFocused.app.pid,
          let nativeWorkspace = nativeFocused.nodeWorkspace, !nativeWorkspace.isVisible,
          let rememberedId = nativeFocused.app.lastFocusedWindowId,
          let remembered = Window.get(byId: rememberedId), remembered.app === nativeFocused.app,
          remembered.layoutReason == .standard,
          let rememberedWorkspace = remembered.nodeWorkspace, rememberedWorkspace.isVisible,
          rememberedWorkspace.workspaceMonitor.uuid != nativeWorkspace.workspaceMonitor.uuid
    else { return nil }
    return remembered
}
