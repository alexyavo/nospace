import Common
import Foundation

private struct PendingWindowLaunch {
    let id = UUID()
    let workspaceName: String
    let expiresAt: ContinuousClock.Instant
    var windowId: UInt32?
}

@MainActor private var pendingWindowLaunches: [String: PendingWindowLaunch] = [:]

/// An explicit new-window launch must not follow the app's old window while the new one is being created.
@MainActor
func beginWindowLaunch(appBundleId: String, now: ContinuousClock.Instant = .now) {
    let launch = PendingWindowLaunch(workspaceName: focus.workspace.name, expiresAt: now.advanced(by: .seconds(5)))
    pendingWindowLaunches[appBundleId] = launch
    if !isUnitTest {
        Task.startUnstructured { @MainActor in
            try await Task.sleep(until: launch.expiresAt, clock: .continuous)
            if pendingWindowLaunches[appBundleId]?.id == launch.id {
                pendingWindowLaunches[appBundleId] = nil
                scheduleCancellableCompleteRefreshSession(.hotkeyBinding)
            }
        }
    }
}

/// Explicit focus changes and switching to unrelated apps abandon outstanding launch requests.
@MainActor func cancelPendingWindowLaunches() {
    pendingWindowLaunches = [:]
}

@MainActor
private func pendingWindowLaunch(appBundleId: String?, now: ContinuousClock.Instant) -> PendingWindowLaunch? {
    guard let appBundleId, let launch = pendingWindowLaunches[appBundleId] else { return nil }
    guard now < launch.expiresAt else {
        pendingWindowLaunches[appBundleId] = nil
        return nil
    }
    return launch
}

/// Called only for a newly registered conventional window, after its AX reads have completed.
@MainActor
func workspaceForWindowLaunch(windowId: UInt32, appBundleId: String?, now: ContinuousClock.Instant = .now) -> Workspace? {
    guard let appBundleId, var launch = pendingWindowLaunch(appBundleId: appBundleId, now: now), launch.windowId == nil else { return nil }
    launch.windowId = windowId
    pendingWindowLaunches[appBundleId] = launch
    return Workspace.get(byName: launch.workspaceName)
}

/// Some apps leave their old window focused even after creating the new one. Finish the explicit launch
/// after window-detection rules, and keep ignoring the old window until the native focus command arrives.
@MainActor
func finishWindowLaunch(_ window: Window) {
    guard let appBundleId = window.app.rawAppBundleId,
          let launch = pendingWindowLaunch(appBundleId: appBundleId, now: .now), launch.windowId == window.windowId
    else { return }
    if window.nodeWorkspace?.name != launch.workspaceName {
        pendingWindowLaunches[appBundleId] = nil
        focus.windowOrNil?.nativeFocus()
    } else if window.focusWindow() {
        pendingWindowLaunches[appBundleId] = launch // setFocus cancels outstanding requests.
        window.nativeFocus()
    }
}

@MainActor
func shouldIgnoreFocusDuringWindowLaunch(_ window: Window, now: ContinuousClock.Instant = .now) -> Bool {
    guard let appBundleId = window.app.rawAppBundleId,
          let launch = pendingWindowLaunch(appBundleId: appBundleId, now: now)
    else { return false }
    if window.windowId == launch.windowId {
        pendingWindowLaunches[appBundleId] = nil
        return false
    }
    return true
}
