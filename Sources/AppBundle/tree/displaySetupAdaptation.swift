import AppKit
import Common

/// A display setup that has never been active before gets the workspace-to-monitor assignment of the most similar
/// remembered display setup. E.g. at a new desk, the vertical monitor gets the workspaces that the vertical monitor of
/// the old desk had, wherever it's placed
///
/// Monitors of the two display setups are paired by (in the order of importance):
/// 1. Identity. A monitor that was part of the remembered display setup gets its own workspaces
/// 2. Orientation (portrait or landscape)
/// 3. Resolution
/// 4. Model name
/// 5. Position (the left-to-right order). Only to tell apart monitors that are alike
///
/// The most similar display setup is the one with the best pairs. Of equally similar ones, the most recently active one.
/// Workspaces of remembered monitors that are left without a pair keep their monitor
/// (see ``Workspace/workspaceMonitor`` for how they are displayed). A display setup that leaves a connected monitor
/// without a pair is the last resort: the monitor would get no workspaces
@MainActor
func adaptSimilarDisplaySetup(to monitors: [MonitorInfo]) -> DisplaySetupMemory? {
    let newSetupKey = DisplaySetup(monitors.map(\.uuid)).key
    let newShapes = MonitorShape.of(monitors.map { ($0.uuid, MonitorProfile($0)) })
    let candidates = displaySetupMemories
        .filter { key, memory in key != newSetupKey && !memory.visibleWorkspaces.isEmpty }
        .map { key, memory in
            let oldShapes = MonitorShape.of(DisplaySetup(key: key).monitors.map { ($0, monitorProfiles[$0]) })
            return (key: key, memory: memory, matching: bestMatching(oldShapes, newShapes))
        }
    let best = candidates.min { a, b in
        if a.matching.cost != b.matching.cost { return a.matching.cost < b.matching.cost }
        let (aDate, bDate) = (a.memory.lastActivatedAt ?? .distantPast, b.memory.lastActivatedAt ?? .distantPast)
        return aDate != bDate ? aDate > bDate : a.key < b.key
    }
    guard let best else { return nil }
    let newMonitor = best.matching.pairs
    return DisplaySetupMemory(
        visibleWorkspaces: Dictionary(uniqueKeysWithValues: best.memory.visibleWorkspaces.compactMap { old, workspace in
            newMonitor[old].map { ($0, workspace) }
        }),
        workspaceMonitors: best.memory.workspaceMonitors.compactMapValues { newMonitor[$0] },
    )
}

private struct MonitorShape {
    let uuid: MonitorUuid
    let profile: MonitorProfile?
    /// The left-to-right order in the display setup. Unknown for monitors without a profile
    let position: Int?

    static func of(_ monitors: [(MonitorUuid, MonitorProfile?)]) -> [MonitorShape] {
        let leftToRight = monitors.compactMap { uuid, profile in profile.map { (uuid, $0) } }
            .sorted { ($0.1.topLeftX, $0.1.topLeftY) < ($1.1.topLeftX, $1.1.topLeftY) }
            .map(\.0)
        return monitors.map { uuid, profile in
            MonitorShape(uuid: uuid, profile: profile, position: leftToRight.firstIndex(of: uuid))
        }
    }
}

/// Pairs as many monitors as possible, with the lowest total cost.
/// Display setups have a handful of monitors, so all the combinations are tried
private func bestMatching(_ old: [MonitorShape], _ new: [MonitorShape]) -> (cost: Double, pairs: [MonitorUuid: MonitorUuid]) {
    var best: (cost: Double, pairs: [MonitorUuid: MonitorUuid]) = (.infinity, [:])
    func visit(_ index: Int, _ usedNew: Set<Int>, _ cost: Double, _ pairs: [MonitorUuid: MonitorUuid]) {
        if cost >= best.cost { return }
        if index == old.count {
            best = (cost, pairs)
            return
        }
        for (newIndex, newShape) in new.enumerated() where !usedNew.contains(newIndex) {
            var pairs = pairs
            pairs[old[index].uuid] = newShape.uuid
            visit(index + 1, usedNew.union([newIndex]), cost + pairCost(old[index], newShape), pairs)
        }
        // Leave the old monitor without a pair only if there are more old monitors left than new ones
        if old.count - index > new.count - usedNew.count {
            visit(index + 1, usedNew, cost, pairs)
        }
    }
    let unpairedCost = old.count > new.count
        ? Double(old.count - new.count) * oldMonitorWithoutPairCost
        : Double(new.count - old.count) * newMonitorWithoutPairCost
    visit(0, [], unpairedCost, [:])
    return best
}

/// The workspaces of a remembered monitor without a pair are displayed on the biggest monitor of the same orientation,
/// which is fine
private let oldMonitorWithoutPairCost = 2.0
/// A connected monitor without a pair gets no workspaces, and they pile up on the other monitors. E.g. macOS connects
/// the monitors of a desk one by one, and the intermediate display setup (the laptop and one of the monitors) must not
/// be preferred over a remembered desk with all of its monitors
private let newMonitorWithoutPairCost = 5.0

private func pairCost(_ old: MonitorShape, _ new: MonitorShape) -> Double {
    if old.uuid == new.uuid { return 0 }
    guard let oldProfile = old.profile, let newProfile = new.profile else { return 2 }
    var cost = 1.0
    if oldProfile.isPortrait != newProfile.isPortrait { cost += 4 }
    cost += abs(log(oldProfile.width / newProfile.width)) + abs(log(oldProfile.height / newProfile.height))
    if oldProfile.name != newProfile.name { cost += 0.5 }
    if let oldPosition = old.position, let newPosition = new.position {
        cost += 0.05 * Double(abs(oldPosition - newPosition))
    }
    return cost
}
