import Common

/// A direct workspace selection changes visibility and focus, not arbitrary hidden trees.
/// Callbacks can invalidate this assumption; those commands retain the full refresh path.
@MainActor
final class WorkspaceSwitchScope {
    private let previouslyVisible: [MonitorUuid: Workspace]
    private let previouslyFocused: Workspace
    var requiresFullRefresh = false

    init() {
        previouslyVisible = Dictionary(uniqueKeysWithValues: monitorInfos.map { ($0.uuid, $0.activeWorkspace) })
        previouslyFocused = focus.workspace
    }

    var affectedWorkspaces: Set<Workspace> {
        let currentlyVisible = Dictionary(uniqueKeysWithValues: monitorInfos.map { ($0.uuid, $0.activeWorkspace) })
        var result: Set<Workspace> = [previouslyFocused, focus.workspace]
        for monitor in Set(previouslyVisible.keys).union(currentlyVisible.keys) {
            if previouslyVisible[monitor] != currentlyVisible[monitor] {
                if let workspace = previouslyVisible[monitor] { result.insert(workspace) }
                if let workspace = currentlyVisible[monitor] { result.insert(workspace) }
            }
        }
        return result
    }

    func willRun(_ command: any Command) {
        if !command.isDirectWorkspaceSelection && !(command is MoveMouseCommand) {
            requiresFullRefresh = true
        }
    }
}

@TaskLocal
var workspaceSwitchScope: WorkspaceSwitchScope? = nil

extension Command {
    var isDirectWorkspaceSelection: Bool {
        if let command = self as? WorkspaceCommand, case .direct = command.args.target.val { return true }
        return self is WorkspaceBackAndForthCommand
    }
}

extension Shell where T == any Command {
    var isDirectWorkspaceSelection: Bool {
        if case .cmd(let command) = self { return command.isDirectWorkspaceSelection }
        return false
    }
}
