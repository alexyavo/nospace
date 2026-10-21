import AppKit
import Common

@MainActor private var workspaceNameToWorkspace: [String: Workspace] = [:]

@MainActor private var monitorToPrevVisibleWorkspace: [MonitorUuid: String] = [:]
@MainActor private var monitorToVisibleWorkspace: [MonitorUuid: Workspace] = [:]
@MainActor private var visibleWorkspaceToMonitor: [Workspace: MonitorUuid] = [:]
/// The last known rect of every monitor that has been connected at least once.
/// Workspaces of disconnected monitors are displayed on the closest connected monitor
@MainActor private var monitorToLastKnownRect: [MonitorUuid: Rect] = [:]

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
    return (1 ... Int.max).lazy
        .map { Workspace.get(byName: String($0)) }
        .first { $0.isEffectivelyEmpty && !$0.isVisible && !config.persistentWorkspaces.contains($0.name) && $0.forceAssignedMonitor == nil }
        .orDie("Can't create empty workspace")
}

final class Workspace: TreeNode, NonLeafTreeNodeObject, Hashable, Comparable {
    let name: String
    nonisolated private let nameLogicalSegments: StringLogicalSegments
    /// `assignedMonitor` must be interpreted only when the workspace is invisible
    fileprivate var assignedMonitor: MonitorUuid? = nil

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
    @MainActor
    var isVisible: Bool { visibleWorkspaceToMonitor.keys.contains(self) }
    @MainActor
    var workspaceMonitor: MonitorInfo {
        if let forceAssignedMonitor { return forceAssignedMonitor }
        guard let monitor = visibleWorkspaceToMonitor[self] ?? assignedMonitor else { return mainMonitorInfo }
        let monitors = monitorInfos
        return monitors.first { $0.uuid == monitor }
            // The monitor is disconnected
            ?? monitorToLastKnownRect[monitor].flatMap { $0.center.monitorApproximation(among: monitors) }
            ?? mainMonitorInfo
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
            .compactMap { monitor, workspace in monitorToLastKnownRect[monitor].map { (workspace, ($0.center - center).vectorLength) } }
            .minBy { $0.1 }?.0
            ?? getStubWorkspace(forMonitor: uuid)
    }

    @MainActor
    func setActiveWorkspace(_ workspace: Workspace) -> Bool {
        uuid.setActiveWorkspace(workspace)
    }
}

@MainActor
func resetMonitorsForTests() {
    unsafe testMonitorInfos = nil
    monitorToPrevVisibleWorkspace = [:]
    monitorToVisibleWorkspace = [:]
    visibleWorkspaceToMonitor = [:]
    monitorToLastKnownRect = [:]
}

@MainActor
func gcMonitors() {
    let monitors = monitorInfos
    for monitor in monitors {
        monitorToLastKnownRect[monitor.uuid] = monitor.rect
    }
    let uuids = monitors.map(\.uuid)
    if monitorToVisibleWorkspace.keys.toSet() != uuids.toSet() {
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
        monitorToLastKnownRect[monitor.uuid] = monitor.rect
    }
    let newMonitors = monitors.map(\.uuid)

    let oldMonitorToVisibleWorkspace = monitorToVisibleWorkspace
    monitorToVisibleWorkspace = [:]
    visibleWorkspaceToMonitor = [:]
    // Workspaces of disconnected monitors keep `assignedMonitor`, so that they return to the monitor once it's reconnected
    for (oldMonitor, workspace) in oldMonitorToVisibleWorkspace where !newMonitors.contains(oldMonitor) {
        monitorToPrevVisibleWorkspace[oldMonitor] = workspace.name
    }

    for newMonitor in newMonitors {
        if let existingVisibleWorkspace = oldMonitorToVisibleWorkspace[newMonitor],
           newMonitor.setActiveWorkspace(existingVisibleWorkspace)
        {
            continue
        }
        let stubWorkspace = getStubWorkspace(forMonitor: newMonitor)
        check(newMonitor.setActiveWorkspace(stubWorkspace),
              "getStubWorkspace generated incompatible stub workspace (\(stubWorkspace)) for the monitor (\(newMonitor)")
    }
}

@MainActor
private func isValidAssignment(workspace: Workspace, monitor: MonitorUuid) -> Bool {
    switch workspace.forceAssignedMonitor {
        case let forceAssigned? where forceAssigned.uuid != monitor: false
        default: true
    }
}
