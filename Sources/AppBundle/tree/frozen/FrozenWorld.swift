struct FrozenWorld: Sendable, Codable {
    let workspaces: [FrozenWorkspace]
    let monitors: [FrozenMonitor]
    let windowIds: Set<UInt32>

    @MainActor static func freeze() -> FrozenWorld {
        let allWs = Workspace.all
        return FrozenWorld(
            workspaces: allWs.map { FrozenWorkspace($0) },
            monitors: monitorInfos.map(FrozenMonitor.init),
            windowIds: allWs.flatMap { collectAllWindowIdsRecursive($0) }.toSet(),
        )
    }

    /// Drops windows that don't satisfy the predicate
    func filterWindows(_ predicate: (FrozenWindow) -> Bool) -> FrozenWorld {
        let workspaces = workspaces.map { $0.filterWindows(predicate) }
        return FrozenWorld(
            workspaces: workspaces,
            monitors: monitors,
            windowIds: workspaces.flatMap(\.allWindowIds).toSet(),
        )
    }
}

func collectAllWindowIdsRecursive(_ node: TreeNode) -> [UInt32] {
    if let window = node as? Window { return [window.windowId] }
    var result = [UInt32]()
    for child in node.children {
        result += collectAllWindowIdsRecursive(child)
    }
    return result
}
