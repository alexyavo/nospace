import AppKit
import Common

@MainActor
var appForTests: (any AbstractApp)? = nil

@MainActor
private var focusedApp: (any AbstractApp)? {
    get async throws {
        if isUnitTest {
            return appForTests
        } else {
            check(appForTests == nil)
            return switch NSWorkspace.shared.frontmostApplication {
                case let frontmostApplication?: try await MacApp.getOrRegister(frontmostApplication)
                case nil: nil
            }
        }
    }
}

@MainActor
func getNativeFocusedWindow(_ cm: CancellationMode) async throws -> Window? {
    let window = try await focusedApp?.getFocusedWindow(cm)
    // AX reads and window registration can finish after their refresh was superseded.
    try checkCancellation(cm)
    return window
}

/// App activation can briefly report different windows on different monitors. Following every report leaves
/// multiple workspaces visible. Wait for a stable sample when activating another app or revealing a hidden
/// workspace; newer notifications cancel this refresh. The initial activation sample can still be visible.
/// Changes within an already active visible workspace and direct commands don't need the settling delay.
@MainActor
func getNativeFocusedWindowForRefresh(
    read: @MainActor () async throws -> Window? = { try await getNativeFocusedWindow(.cancellable) },
    settle: @MainActor () async throws -> () = { try await Task.sleep(for: .milliseconds(100)) },
) async throws -> Window? {
    var candidate = try await read()
    try checkCancellation()
    while monitorInfos.count > 1, let window = candidate, let workspace = window.nodeWorkspace,
          !workspace.isVisible || window.app.pid != focus.windowOrNil?.app.pid
    {
        try await settle()
        try checkCancellation()
        let latest = try await read()
        try checkCancellation()
        if latest?.windowId == candidate?.windowId { return latest }
        candidate = latest
    }
    return candidate
}
