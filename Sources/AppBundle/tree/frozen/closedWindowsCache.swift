import AppKit
import Common

/// First line of defence against lock screen
///
/// When you lock the screen, all accessibility API becomes unobservable (all attributes become empty, window id
/// becomes nil, etc.) which tricks AeroSpace into thinking that all windows were closed.
/// That's why every time a window dies AeroSpace caches the "entire world" (unless window is already presented in the cache)
/// so that once the screen is unlocked, AeroSpace could restore windows to where they were
@MainActor private var closedWindowsCache = FrozenWorld(workspaces: [], monitors: [], windowIds: [])

struct FrozenMonitor: Sendable, Codable {
    let uuid: MonitorUuid
    let visibleWorkspace: String

    @MainActor init(_ monitor: MonitorInfo) {
        uuid = monitor.uuid
        visibleWorkspace = monitor.activeWorkspace.name
    }
}

struct FrozenWorkspace: Sendable, Codable {
    let name: String
    let monitor: FrozenMonitor // todo drop this property, once monitor to workspace assignment migrates to TreeNode
    /// nil only if all the windows were filtered out with ``filterWindows(_:)``
    let rootTilingNode: FrozenContainer?
    let floatingWindows: [FrozenWindow]
    let macosUnconventionalWindows: [FrozenWindow]
    /// See ``Workspace/layoutMonitorOrientation``. Optional: state files written before the field was added don't have it
    let layoutMonitorOrientation: Orientation?

    init(
        name: String,
        monitor: FrozenMonitor,
        rootTilingNode: FrozenContainer?,
        floatingWindows: [FrozenWindow],
        macosUnconventionalWindows: [FrozenWindow],
        layoutMonitorOrientation: Orientation?,
    ) {
        self.name = name
        self.monitor = monitor
        self.rootTilingNode = rootTilingNode
        self.floatingWindows = floatingWindows
        self.macosUnconventionalWindows = macosUnconventionalWindows
        self.layoutMonitorOrientation = layoutMonitorOrientation
    }

    @MainActor init(_ workspace: Workspace) {
        name = workspace.name
        monitor = FrozenMonitor(workspace.workspaceMonitor)
        rootTilingNode = FrozenContainer(workspace.rootTilingContainer)
        floatingWindows = workspace.floatingWindows.map(FrozenWindow.init)
        macosUnconventionalWindows =
            workspace.macOsNativeHiddenAppsWindowsContainer.children.map { FrozenWindow($0 as! Window) } +
            workspace.macOsNativeFullscreenWindowsContainer.children.map { FrozenWindow($0 as! Window) }
        layoutMonitorOrientation = workspace.layoutMonitorOrientation
    }
}

extension FrozenWorkspace {
    var allWindowIds: [UInt32] {
        (rootTilingNode.map(collectAllWindowIdsRecursive) ?? []) + floatingWindows.map(\.id) + macosUnconventionalWindows.map(\.id)
    }

    func filterWindows(_ predicate: (FrozenWindow) -> Bool) -> FrozenWorkspace {
        FrozenWorkspace(
            name: name,
            monitor: monitor,
            rootTilingNode: rootTilingNode?.filterWindows(predicate),
            floatingWindows: floatingWindows.filter(predicate),
            macosUnconventionalWindows: macosUnconventionalWindows.filter(predicate),
            layoutMonitorOrientation: layoutMonitorOrientation,
        )
    }
}

private func collectAllWindowIdsRecursive(_ container: FrozenContainer) -> [UInt32] {
    container.children.flatMap {
        switch $0 {
            case .window(let w): [w.id]
            case .container(let c): collectAllWindowIdsRecursive(c)
        }
    }
}

@MainActor func cacheClosedWindowIfNeeded() {
    let allWindowIds = Workspace.all.flatMap { collectAllWindowIdsRecursive($0) }.toSet()
    if allWindowIds.isSubset(of: closedWindowsCache.windowIds) {
        return // already cached
    }
    closedWindowsCache = .freeze()
}

@MainActor func restoreClosedWindowsCacheIfNeeded(newlyDetectedWindow: Window) async throws -> Bool {
    if !closedWindowsCache.windowIds.contains(newlyDetectedWindow.windowId) {
        return false
    }
    try await restore(closedWindowsCache)
    return true
}

@MainActor func restore(_ world: FrozenWorld) async throws {
    let monitors = monitorInfos
    let uuidToMonitor = monitors.grouped { $0.uuid }

    for frozenWorkspace in world.workspaces {
        let workspace = Workspace.get(byName: frozenWorkspace.name)
        _ = uuidToMonitor[frozenWorkspace.monitor.uuid]?
            .singleOrNil()?
            .setActiveWorkspace(workspace)
        for frozenWindow in frozenWorkspace.floatingWindows {
            MacWindow.get(byId: frozenWindow.id)?.bindAsFloatingWindow(to: workspace)
        }
        for frozenWindow in frozenWorkspace.macosUnconventionalWindows { // Will get fixed by normalizations
            MacWindow.get(byId: frozenWindow.id)?.bindAsFloatingWindow(to: workspace)
        }
        guard let rootTilingNode = frozenWorkspace.rootTilingNode else { continue }
        let prevRoot = workspace.rootTilingContainer // Save prevRoot into a variable to avoid it being garbage collected earlier than needed
        let potentialOrphans = prevRoot.allLeafWindowsRecursive
        prevRoot.unbindFromParent()
        restoreTreeRecursive(frozenContainer: rootTilingNode, parent: workspace, index: INDEX_BIND_LAST)
        if let orientation = frozenWorkspace.layoutMonitorOrientation {
            workspace.layoutMonitorOrientation = orientation
        }
        for window in (potentialOrphans - workspace.rootTilingContainer.allLeafWindowsRecursive) {
            try await window.relayoutWindow(on: workspace, .cancellable, forceTile: true)
        }
    }

    for monitor in world.monitors {
        _ = uuidToMonitor[monitor.uuid]?
            .singleOrNil()?
            .setActiveWorkspace(Workspace.get(byName: monitor.visibleWorkspace))
    }
}

@discardableResult
@MainActor
private func restoreTreeRecursive(frozenContainer: FrozenContainer, parent: NonLeafTreeNodeObject, index: Int) -> Bool {
    let container = TilingContainer(
        parent: parent,
        adaptiveWeight: frozenContainer.weight,
        frozenContainer.orientation,
        frozenContainer.layout,
        index: index,
    )

    for (index, child) in frozenContainer.children.enumerated() {
        switch child {
            case .window(let w):
                // Stop the loop if can't find the window, because otherwise all the subsequent windows will have incorrect index
                guard let window = MacWindow.get(byId: w.id) else { return false }
                window.bind(to: container, adaptiveWeight: w.weight, index: index)
            case .container(let c):
                // There is no reason to continue
                if !restoreTreeRecursive(frozenContainer: c, parent: container, index: index) { return false }
        }
    }
    return true
}

// Consider the following case:
// 1. Close window
// 2. The previous step lead to caching the whole world
// 3. Change something in the layout
// 4. Lock the screen
// 5. The cache won't be updated because all alive windows are already cached
// 6. Unlock the screen
// 7. The wrong cache is used
//
// That's why we have to reset the cache every time layout changes. The layout can only be changed by running commands
// and with mouse manipulations
@MainActor func resetClosedWindowsCache() {
    closedWindowsCache = FrozenWorld(workspaces: [], monitors: [], windowIds: [])
}
