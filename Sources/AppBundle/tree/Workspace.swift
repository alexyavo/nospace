import AppKit
import Common

@MainActor private var workspaceNameToWorkspace: [String: Workspace] = [:]

@MainActor private var monitorToPrevVisibleWorkspace: [MonitorUuid: String] = [:]
@MainActor private var monitorToVisibleWorkspace: [MonitorUuid: Workspace] = [:]
@MainActor private var visibleWorkspaceToMonitor: [Workspace: MonitorUuid] = [:]
/// Every monitor that has been connected at least once. Workspaces of disconnected monitors are displayed on a monitor of
/// the same orientation (see ``Workspace/workspaceMonitor``). New display setups are matched against remembered ones by it
@MainActor var monitorProfiles: [MonitorUuid: MonitorProfile] = [:]

@MainActor private var currentDisplaySetup: DisplaySetup? = nil
/// Key: ``DisplaySetup/key``
@MainActor var displaySetupMemories: [String: DisplaySetupMemory] = [:]

/// The set of connected monitors. E.g. "the laptop alone" or "the laptop and two external monitors"
struct DisplaySetup: Equatable, Sendable {
    let monitors: [MonitorUuid]

    init(_ monitors: [MonitorUuid]) { self.monitors = monitors.sorted() }
    init(key: String) { self.init(key.components(separatedBy: " + ").map(MonitorUuid.init)) }

    var key: String { monitors.map(\.raw).joined(separator: " + ") }
}

/// Workspace-to-monitor assignment as it was the last time the display setup was active.
/// It's restored once the display setup becomes active again
struct DisplaySetupMemory: Equatable, Sendable, Codable {
    var visibleWorkspaces: [MonitorUuid: String] = [:]
    var workspaceMonitors: [String: MonitorUuid] = [:]
    var lastActivatedAt: Date? = nil
}

// The returned workspace must be invisible and it must belong to the requested monitor
@MainActor func getStubWorkspace(for monitor: MonitorInfo) -> Workspace {
    getStubWorkspace(forMonitor: monitor.uuid)
}

@MainActor
private func getStubWorkspace(forMonitor monitor: MonitorUuid) -> Workspace {
    if let prev = monitorToPrevVisibleWorkspace[monitor].map({ Workspace.get(byName: $0) }),
       !prev.isVisible && prev.workspaceMonitor.uuid == monitor && prev.forceAssignedMonitor == nil
    {
        return prev
    }
    if let candidate = Workspace.all
        .first(where: { !$0.isVisible && $0.workspaceMonitor.uuid == monitor })
    {
        return candidate
    }
    return getEmptyUnassignedWorkspace()
}

/// The returned workspace can be assigned to any monitor
@MainActor
private func getEmptyUnassignedWorkspace() -> Workspace {
    (1 ... Int.max).lazy
        .map { Workspace.get(byName: String($0)) }
        .first { $0.isEffectivelyEmpty && !$0.isVisible && !config.persistentWorkspaces.contains($0.name) && $0.forceAssignedMonitor == nil }
        .orDie("Can't create empty workspace")
}

final class Workspace: TreeNode, NonLeafTreeNodeObject, Hashable, Comparable {
    let name: String
    nonisolated private let nameLogicalSegments: StringLogicalSegments
    /// `assignedMonitor` must be interpreted only when the workspace is invisible
    fileprivate var assignedMonitor: MonitorUuid? = nil
    /// The orientation of the monitor that the tiling layout is arranged for. See ``fitLayoutOrientation(to:)``
    var layoutMonitorOrientation: Orientation? = nil

    @MainActor
    private init(_ name: String) {
        self.name = name
        self.nameLogicalSegments = name.toLogicalSegments()
        super.init(parent: NilTreeNode.instance, adaptiveWeight: 0, index: 0)
    }

    @MainActor static var all: [Workspace] {
        workspaceNameToWorkspace.values.sorted()
    }

    @MainActor static func get(byName name: String) -> Workspace {
        if let existing = workspaceNameToWorkspace[name] {
            return existing
        } else {
            let workspace = Workspace(name)
            // Workspaces are garbage collected once they become empty. Bring them back to where they were
            workspace.assignedMonitor = currentDisplaySetup.flatMap { displaySetupMemories[$0.key]?.workspaceMonitors[name] }
            workspaceNameToWorkspace[name] = workspace
            return workspace
        }
    }

    nonisolated static func < (lhs: Workspace, rhs: Workspace) -> Bool {
        lhs.nameLogicalSegments < rhs.nameLogicalSegments
    }

    override func getWeight(_ targetOrientation: Orientation) -> CGFloat {
        workspaceMonitor.visibleRectPaddedByOuterGaps.getDimension(targetOrientation)
    }

    override func setWeight(_ targetOrientation: Orientation, _ newValue: CGFloat) {
        die("It's not possible to change weight of Workspace")
    }

    @MainActor
    var description: String {
        let description = [
            ("name", name),
            ("isVisible", String(isVisible)),
            ("isEffectivelyEmpty", String(isEffectivelyEmpty)),
            ("doKeepAlive", String(config.persistentWorkspaces.contains(name))),
        ].map { "\($0.0): \(String(describing: $0.1).singleQuoted)" }.joined(separator: ", ")
        return "Workspace(\(description))"
    }

    @MainActor
    static func garbageCollectUnusedWorkspaces() {
        for name in config.persistentWorkspaces {
            _ = get(byName: name) // Make sure that all persistent workspaces are "cached"
        }
        workspaceNameToWorkspace = workspaceNameToWorkspace.filter { (_, workspace: Workspace) in
            config.persistentWorkspaces.contains(workspace.name) ||
                !workspace.isEffectivelyEmpty ||
                workspace.isVisible ||
                workspace.name == focus.workspace.name
        }
    }

    nonisolated static func == (lhs: Workspace, rhs: Workspace) -> Bool {
        check((lhs === rhs) == (lhs.name == rhs.name), "lhs: \(lhs) rhs: \(rhs)")
        return lhs === rhs
    }

    nonisolated func hash(into hasher: inout Hasher) { hasher.combine(name) }
}

extension Workspace {
    /// Displays the workspace on the monitor. The monitor that displayed the workspace before gets another workspace.
    /// Fails if `workspace-to-monitor-force-assignment` doesn't allow it
    @MainActor
    func move(to monitor: MonitorInfo) -> Bool {
        let prevMonitor = isVisible ? workspaceMonitor : nil
        guard monitor.setActiveWorkspace(self) else { return false }
        if let prevMonitor, prevMonitor.uuid != monitor.uuid {
            let stubWorkspace = getStubWorkspace(for: prevMonitor)
            // On failure, the monitor is left without visible workspace. rearrangeWorkspacesOnMonitors repairs it
            checkOrRecover(
                prevMonitor.setActiveWorkspace(stubWorkspace),
                "getStubWorkspace generated incompatible stub workspace (\(stubWorkspace)) for the monitor (\(prevMonitor)",
            )
        }
        return true
    }

    @MainActor
    var isVisible: Bool { visibleWorkspaceToMonitor.keys.contains(self) }
    @MainActor
    var workspaceMonitor: MonitorInfo {
        if let forceAssignedMonitor { return forceAssignedMonitor }
        guard let monitor = visibleWorkspaceToMonitor[self] ?? assignedMonitor else { return mainMonitorInfo }
        let monitors = monitorInfos
        return monitors.first { $0.uuid == monitor }
            // The monitor is disconnected, and the display setup doesn't place the workspace on another monitor
            ?? biggestMonitor(of: monitorProfiles[monitor]?.orientation ?? layoutMonitorOrientation, among: monitors)
            ?? mainMonitorInfo
    }
}

/// The biggest monitor of the orientation (wide or vertical). The biggest monitor of the other orientation if there is
/// none. Of equally big monitors, the main one, then the leftmost one
private func biggestMonitor(of orientation: Orientation?, among monitors: [MonitorInfo]) -> MonitorInfo? {
    let sameOrientation = monitors.filter { $0.orientation == orientation }
    return (sameOrientation.isEmpty ? monitors : sameOrientation).max { a, b in
        (a.width * a.height, a.isMain ? 1 : 0, -a.rect.topLeftX) < (b.width * b.height, b.isMain ? 1 : 0, -b.rect.topLeftX)
    }
}

extension MonitorInfo {
    @MainActor
    var activeWorkspace: Workspace {
        if let existing = monitorToVisibleWorkspace[uuid] {
            return existing
        }
        // What if monitor configuration changed? (the monitor was connected)
        rearrangeWorkspacesOnMonitors()
        if let existing = monitorToVisibleWorkspace[uuid] {
            return existing
        }
        // `self` is a stale snapshot of a monitor that is no longer connected (the display configuration changed after
        // `self` was captured). Don't recurse, it never terminates https://github.com/nikitabobko/AeroSpace/issues/506
        let center = rect.center
        return monitorToVisibleWorkspace
            .compactMap { monitor, workspace in monitorProfiles[monitor].map { (workspace, ($0.rect.center - center).vectorLength) } }
            .minBy { $0.1 }?.0
            ?? getStubWorkspace(forMonitor: uuid)
    }

    @MainActor
    func setActiveWorkspace(_ workspace: Workspace) -> Bool {
        let result = uuid.setActiveWorkspace(workspace)
        if result { rememberDisplaySetup(changedWorkspace: workspace) }
        return result
    }
}

@MainActor
func resetMonitorsForTests() {
    unsafe testMonitorInfos = nil
    monitorToPrevVisibleWorkspace = [:]
    monitorToVisibleWorkspace = [:]
    visibleWorkspaceToMonitor = [:]
    monitorProfiles = [:]
    currentDisplaySetup = nil
    displaySetupMemories = [:]
}

@MainActor
func gcMonitors() {
    let monitors = monitorInfos
    for monitor in monitors {
        monitorProfiles[monitor.uuid] = MonitorProfile(monitor)
    }
    let uuids = monitors.map(\.uuid)
    if monitorToVisibleWorkspace.keys.toSet() != uuids.toSet() || currentDisplaySetup != DisplaySetup(uuids) {
        rearrangeWorkspacesOnMonitors()
    }
}

extension MonitorUuid {
    @MainActor
    fileprivate func setActiveWorkspace(_ workspace: Workspace) -> Bool {
        if !isValidAssignment(workspace: workspace, monitor: self) {
            return false
        }
        if let prevMonitor = visibleWorkspaceToMonitor[workspace] {
            visibleWorkspaceToMonitor.removeValue(forKey: workspace)
            monitorToPrevVisibleWorkspace[prevMonitor] =
                monitorToVisibleWorkspace.removeValue(forKey: prevMonitor)?.name
        }
        if let prevWorkspace = monitorToVisibleWorkspace[self] {
            monitorToPrevVisibleWorkspace[self] =
                monitorToVisibleWorkspace.removeValue(forKey: self)?.name
            visibleWorkspaceToMonitor.removeValue(forKey: prevWorkspace)
        }
        visibleWorkspaceToMonitor[workspace] = self
        monitorToVisibleWorkspace[self] = workspace
        workspace.assignedMonitor = self
        return true
    }
}

@MainActor
private func rearrangeWorkspacesOnMonitors() {
    let monitors = monitorInfos
    for monitor in monitors {
        monitorProfiles[monitor.uuid] = MonitorProfile(monitor)
    }
    let newMonitors = monitors.map(\.uuid)

    let newDisplaySetup = DisplaySetup(newMonitors)
    let isDisplaySetupChanged = newDisplaySetup != currentDisplaySetup
    if isDisplaySetupChanged {
        if displaySetupMemories[newDisplaySetup.key] == nil {
            displaySetupMemories[newDisplaySetup.key] = adaptSimilarDisplaySetup(to: monitors)
        }
        displaySetupMemories[newDisplaySetup.key, default: DisplaySetupMemory()].lastActivatedAt = .now
    }
    let memory = isDisplaySetupChanged ? displaySetupMemories[newDisplaySetup.key] : nil
    currentDisplaySetup = newDisplaySetup
    if let memory {
        for (workspaceName, monitor) in memory.workspaceMonitors where newMonitors.contains(monitor) {
            workspaceNameToWorkspace[workspaceName]?.assignedMonitor = monitor
        }
    }

    let oldMonitorToVisibleWorkspace = monitorToVisibleWorkspace
    monitorToVisibleWorkspace = [:]
    visibleWorkspaceToMonitor = [:]
    // Workspaces of disconnected monitors keep `assignedMonitor`, so that they return to the monitor once it's reconnected
    for (oldMonitor, workspace) in oldMonitorToVisibleWorkspace where !newMonitors.contains(oldMonitor) {
        monitorToPrevVisibleWorkspace[oldMonitor] = workspace.name
    }

    func trySetActiveWorkspace(_ workspace: Workspace?, on monitor: MonitorUuid) -> Bool {
        guard let workspace, !workspace.isVisible else { return false }
        return monitor.setActiveWorkspace(workspace)
    }
    // 1. The layout that the display setup had the last time it was active
    var monitorsWithoutWorkspace = newMonitors.filter { monitor in
        !trySetActiveWorkspace(memory?.visibleWorkspaces[monitor].map { Workspace.get(byName: $0) }, on: monitor)
    }
    // 2. Monitors that stay connected keep their workspaces
    monitorsWithoutWorkspace = monitorsWithoutWorkspace.filter { monitor in
        !trySetActiveWorkspace(oldMonitorToVisibleWorkspace[monitor], on: monitor)
    }
    for newMonitor in monitorsWithoutWorkspace {
        let stubWorkspace = getStubWorkspace(forMonitor: newMonitor)
        if !checkOrRecover(newMonitor.setActiveWorkspace(stubWorkspace),
                           "getStubWorkspace generated incompatible stub workspace (\(stubWorkspace)) for the monitor (\(newMonitor)")
        {
            _ = newMonitor.setActiveWorkspace(getEmptyUnassignedWorkspace())
        }
    }
    rememberDisplaySetup()
}

@MainActor
private func rememberDisplaySetup(changedWorkspace: Workspace? = nil) {
    // Don't attribute the assignment to the wrong display setup while the display configuration is changing
    guard let currentDisplaySetup, currentDisplaySetup == DisplaySetup(monitorInfos.map(\.uuid)) else { return }
    let connectedMonitors = currentDisplaySetup.monitors.toSet()
    let key = currentDisplaySetup.key
    displaySetupMemories[key, default: DisplaySetupMemory()].visibleWorkspaces = monitorToVisibleWorkspace
        .filter { connectedMonitors.contains($0.key) }
        .mapValues(\.name)
    // Workspaces assigned to disconnected monitors are displayed on approximated monitors. Don't remember them
    let workspaces = changedWorkspace.map { [$0] } ?? Array(workspaceNameToWorkspace.values)
    for workspace in workspaces {
        if let monitor = visibleWorkspaceToMonitor[workspace] ?? workspace.assignedMonitor, connectedMonitors.contains(monitor) {
            displaySetupMemories[key, default: DisplaySetupMemory()].workspaceMonitors[workspace.name] = monitor
        }
    }
}

@MainActor
private func isValidAssignment(workspace: Workspace, monitor: MonitorUuid) -> Bool {
    switch workspace.forceAssignedMonitor {
        case let forceAssigned? where forceAssigned.uuid != monitor: false
        default: true
    }
}
