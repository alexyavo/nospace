import AppKit
import Common

@MainActor
private var activeRefreshTask: Task<(), any Error>? = nil

@MainActor private var lightSessionsInProgress = 0
@MainActor private var pendingRefresh: (RefreshSessionEvent, Bool)? = nil

/// Unit tests can't reconcile against the real system. They observe what would have been scheduled instead
@MainActor var scheduledRefreshesForTests: [(event: RefreshSessionEvent, optimisticallyPreLayoutWorkspaces: Bool)] = []

/// Frame and focus commands of a switch are queued on the affected apps' AX threads. Reconciliation waits for them
/// (see ``MacApp/awaitPendingCommands(timeout:)``), but never longer than this: an app that doesn't answer AX
/// requests must not stall the session, the tray, or the deferred reconciliation of every other app
let workspaceSwitchBarrierTimeout: Duration = .milliseconds(100)

@MainActor
func scheduleCancellableCompleteRefreshSession(
    _ event: RefreshSessionEvent,
    optimisticallyPreLayoutWorkspaces: Bool = false,
) {
    activeRefreshTask?.cancel()
    activeRefreshTask = nil
    // AX notifications from our own frame writes must not start a competing refresh
    // while a command is still arranging its destination and queuing native focus.
    if lightSessionsInProgress > 0 {
        pendingRefresh = (event, optimisticallyPreLayoutWorkspaces || pendingRefresh?.1 == true)
        return
    }
    if isUnitTest {
        scheduledRefreshesForTests.append((event, optimisticallyPreLayoutWorkspaces))
        return
    }
    activeRefreshTask = Task.startUnstructured { @MainActor in
        try checkCancellation()
        await $workspaceSwitchScope.withValue(nil) {
            await runHeavyCompleteRefreshSession(
                event,
                assumeCancellable: true,
                optimisticallyPreLayoutWorkspaces: optimisticallyPreLayoutWorkspaces,
            )
        }
    }
}

@MainActor
func runHeavyCompleteRefreshSession(
    _ event: RefreshSessionEvent,
    assumeCancellable: Bool,
    layoutWorkspaces shouldLayoutWorkspaces: Bool = true,
    optimisticallyPreLayoutWorkspaces: Bool = false,
) async {
    let state = signposter.beginInterval(#function, id: signposter.makeSignpostID(), "event: \(event.profilingName, privacy: .public)")
    defer { signposter.endInterval(#function, state) }
    if !TrayMenuModel.shared.isEnabled { return }
    let res = await Result {
        try await $refreshSessionEvent.withValue(event) {
            let nativeFocused = try await getNativeFocusedWindowForRefresh()
            if let nativeFocused { try await debugWindowsIfRecording(nativeFocused, .cancellable) }
            try checkCancellation()
            updateFocusCache(nativeFocused)

            if shouldLayoutWorkspaces && optimisticallyPreLayoutWorkspaces { try await layoutWorkspaces() }

            await refreshModel_nonCancellable()
            try await refresh()
            gcMonitors()

            updateTrayText()
            SecureInputPanel.shared.refresh()
            try await normalizeLayoutReason()
            if shouldLayoutWorkspaces { try await layoutWorkspaces() }
        }
    }
    switch res {
        case .success(()): schedulePersistState()
        case .failure(let err as CancellationError): checkOrRecover(assumeCancellable, "Non cancellable refresh session was canceled: \(err) (\(type(of: err)))")
        // The next refresh session starts from scratch: it re-reads windows, monitors and focus from macOS
        case .failure(let err): recoverFromBug("Illegal error: \(err)")
    }
}

@MainActor
func runLightSession<T>(
    _ event: RefreshSessionEvent,
    _: RunSessionGuard,
    workspaceSwitch: Bool = false,
    body: @MainActor () async throws -> T,
) async throws -> T {
    let state = signposter.beginInterval(#function, id: signposter.makeSignpostID(), "event: \(event.profilingName, privacy: .public) workspaceSwitch: \(workspaceSwitch)")
    defer { signposter.endInterval(#function, state) }
    activeRefreshTask?.cancel() // Give priority to runSession
    activeRefreshTask = nil
    lightSessionsInProgress += 1
    defer {
        lightSessionsInProgress -= 1
        if lightSessionsInProgress == 0, let (event, optimistic) = pendingRefresh {
            pendingRefresh = nil
            scheduleCancellableCompleteRefreshSession(event, optimisticallyPreLayoutWorkspaces: optimistic)
        }
    }
    return try await $workspaceSwitchScope.withValue(workspaceSwitch ? WorkspaceSwitchScope() : nil) {
        try await $refreshSessionEvent.withValue(event) {
            let nativeFocused = try await getNativeFocusedWindow(.cancellable)
            if let nativeFocused { try await debugWindowsIfRecording(nativeFocused, .cancellable) }
            try checkCancellation()
            updateFocusCache(nativeFocused)
            let focusBefore = focus.windowOrNil

            await refreshModel_nonCancellable()
            let result = try await body()
            await refreshModel_nonCancellable()

            let focusAfter = focus.windowOrNil

            if !event.isFocusFollowsMouse {
                let scope = workspaceSwitchScope
                let affected = scope?.requiresFullRefresh == false ? scope?.affectedWorkspaces : nil
                let layoutState = signposter.beginInterval("commandLayout", id: signposter.makeSignpostID(), "incremental: \(affected != nil) invalidatedBy: \(scope?.invalidatedBy ?? "none", privacy: .public)")
                defer { signposter.endInterval("commandLayout", layoutState) }
                try await layoutWorkspaces(affected: affected)
            }
            if focusBefore != focusAfter {
                focusAfter?.nativeFocus() // syncFocusToMacOs
            }
            if let scope = workspaceSwitchScope, !scope.requiresFullRefresh {
                let apps = Set(scope.affectedWorkspaces.flatMap(\.allLeafWindowsRecursive).compactMap { ($0 as? MacWindow)?.macApp })
                let state = signposter.beginInterval("switchCommandsApplied", id: signposter.makeSignpostID(), "apps: \(apps.count)")
                let drained = await withTaskGroup(of: Bool.self) { group in
                    for app in apps {
                        group.addTask { @Sendable @MainActor in await app.awaitPendingCommands(timeout: workspaceSwitchBarrierTimeout) }
                    }
                    var drained = true
                    for await appDrained in group { drained = drained && appDrained }
                    return drained
                }
                signposter.endInterval("switchCommandsApplied", state, "drained: \(drained)")
            }
            // The full menu index includes every hidden window. Rebuild it in reconciliation.
            updateTrayText(refreshWorkspaceMenu: workspaceSwitchScope?.requiresFullRefresh != false)
            SecureInputPanel.shared.refresh()
            if !event.isFocusFollowsMouse { scheduleCancellableCompleteRefreshSession(event) }
            schedulePersistState()
            return result
        }
    }
}

struct RunSessionGuard: Sendable {
    @MainActor
    static var isServerEnabled: RunSessionGuard? { TrayMenuModel.shared.isEnabled ? forceRun : nil }
    @MainActor
    static func isServerEnabled(orIsEnableCommand command: (any Command)?) -> RunSessionGuard? {
        command is EnableCommand ? .forceRun : .isServerEnabled
    }
    @MainActor
    static func checkServerIsEnabledOrDie(
        file: StaticString = #fileID,
        line: Int = #line,
        column: Int = #column,
        function: String = #function,
    ) -> RunSessionGuard {
        .isServerEnabled ?? dieT("server is disabled", file: file, line: line, column: column, function: function)
    }
    static let forceRun = RunSessionGuard()
    private init() {}
}

@MainActor
func refreshModel_nonCancellable() async {
    if let scope = workspaceSwitchScope, !scope.requiresFullRefresh {
        await checkOnFocusChangedCallbacks_nonCancellable()
        if scope.requiresFullRefresh {
            Workspace.garbageCollectUnusedWorkspaces()
            normalizeContainers()
        } else {
            for workspace in scope.affectedWorkspaces { workspace.normalizeContainers() }
        }
    } else if refreshSessionEvent?.isFocusFollowsMouse == true {
        await checkOnFocusChangedCallbacks_nonCancellable()
    } else {
        Workspace.garbageCollectUnusedWorkspaces()
        await checkOnFocusChangedCallbacks_nonCancellable()
        normalizeContainers()
    }
}

@MainActor
private func refresh() async throws {
    // Garbage collect terminated apps and windows before working with all windows
    let mapping = try await MacApp.refreshAllAndGetAliveWindowIds(frontmostAppBundleId: NSWorkspace.shared.frontmostApplication?.bundleIdentifier)
    let aliveWindowIds = mapping.values.flatMap(id).toSet()

    for window in MacWindow.allWindows {
        if !aliveWindowIds.contains(window.windowId) {
            window.garbageCollect(skipClosedWindowsCache: false)
        }
    }
    for (app, windowIds) in mapping {
        for windowId in windowIds {
            try await MacWindow.getOrRegister(windowId: windowId, macApp: app)
        }
    }
    // Rebuild the tree: alive windows must belong to it. Otherwise, they are neither laid out nor hidden
    for window in MacWindow.allWindows where !window.isBound {
        recoverFromBug("\(window.windowId) of \(window.app.name ?? "") is alive but unbound. Rebinding it to the focused workspace")
        try await window.relayoutWindow(on: focus.workspace, .cancellable)
    }

    // Garbage collect workspaces after apps, because workspaces contain apps.
    Workspace.garbageCollectUnusedWorkspaces()
}

func refreshObs(_: AXObserver, _: AXUIElement, notif: CFString, _: UnsafeMutableRawPointer?) {
    let notif = notif as String
    Task.startUnstructured { @MainActor in
        if !TrayMenuModel.shared.isEnabled { return }
        scheduleCancellableCompleteRefreshSession(.ax(notif))
    }
}

enum OptimalHideCorner {
    case bottomLeftCorner, bottomRightCorner
}

@MainActor
private func layoutWorkspaces(affected: Set<Workspace>? = nil) async throws {
    if !TrayMenuModel.shared.isEnabled {
        for workspace in Workspace.all {
            workspace.allLeafWindowsRecursive.forEach { $0.unhideFromCorner() }
            try await workspace.layoutWorkspace() // Unhide tiling windows from corner
        }
        return
    }
    let monitors = monitorInfos
    var monitorToOptimalHideCorner: [MonitorUuid: OptimalHideCorner] = [:]
    for monitor in monitors {
        let xOff = monitor.width * 0.1
        let yOff = monitor.height * 0.1
        // brc = bottomRightCorner
        let brc1 = monitor.rect.bottomRightCorner + CGPoint(x: 2, y: -yOff)
        let brc2 = monitor.rect.bottomRightCorner + CGPoint(x: -xOff, y: 2)
        let brc3 = monitor.rect.bottomRightCorner + CGPoint(x: 2, y: 2)

        // blc = bottomLeftCorner
        let blc1 = monitor.rect.bottomLeftCorner + CGPoint(x: -2, y: -yOff)
        let blc2 = monitor.rect.bottomLeftCorner + CGPoint(x: xOff, y: 2)
        let blc3 = monitor.rect.bottomLeftCorner + CGPoint(x: -2, y: 2)

        func contains(_ monitor: MonitorInfo, _ point: CGPoint) -> Int { monitor.rect.contains(point) ? 1 : 0 }
        let important = 10

        let corner: OptimalHideCorner =
            monitors.sumOfInt { contains($0, blc1) + contains($0, blc2) + important * contains($0, blc3) } <
            monitors.sumOfInt { contains($0, brc1) + contains($0, brc2) + important * contains($0, brc3) }
            ? .bottomLeftCorner
            : .bottomRightCorner
        monitorToOptimalHideCorner[monitor.uuid] = corner
    }

    // to reduce flicker, first unhide visible workspaces, then hide invisible ones
    for monitor in monitors {
        let workspace = monitor.activeWorkspace
        if let affected, !affected.contains(workspace) { continue }
        workspace.fitLayoutOrientation(to: monitor)
        workspace.allLeafWindowsRecursive.forEach { $0.unhideFromCorner() }
        try await workspace.layoutWorkspace()
    }
    let hiddenCandidates = affected.map(Array.init) ?? Workspace.all
    for workspace in hiddenCandidates where !workspace.isVisible {
        let corner = monitorToOptimalHideCorner[workspace.workspaceMonitor.uuid] ?? .bottomRightCorner
        for window in workspace.allLeafWindowsRecursive {
            try await window.hideInCorner(corner)
        }
    }
}

@MainActor
private func normalizeContainers() {
    // Can't do it only for visible workspace because most of the commands support --window-id and --workspace flags
    for workspace in Workspace.all {
        workspace.normalizeContainers()
    }
}
