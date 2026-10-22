import Foundation

@MainActor private var lastKnownNativeFocusedWindowId: UInt32? = nil

/// The data should flow (from nativeFocused to focused) and
///                      (from nativeFocused to lastKnownNativeFocusedWindowId)
/// Alternative names: takeFocusFromMacOs, syncFocusFromMacOs
@MainActor func updateFocusCache(_ nativeFocused: Window?) {
    if nativeFocused?.parent is MacosPopupWindowsContainer {
        return
    }
    if nativeFocused?.windowId != lastKnownNativeFocusedWindowId {
        if let nativeFocused { followNativeFocus(nativeFocused) }
        lastKnownNativeFocusedWindowId = nativeFocused?.windowId
    }
    nativeFocused?.macAppUnsafe.lastNativeFocusedWindowId = nativeFocused?.windowId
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
    } else {
        _ = nativeFocused.focusWindow()
    }
}
