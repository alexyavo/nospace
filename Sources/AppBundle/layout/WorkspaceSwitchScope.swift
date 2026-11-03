import Common

/// A direct workspace selection changes visibility and focus, not arbitrary hidden trees.
/// Callbacks can invalidate this assumption (see ``Command/canMutateTreeBeyondFocus``). The session then takes
/// the full refresh path, and the signpost names the command that caused it.
@MainActor
final class WorkspaceSwitchScope {
    private let previouslyVisible: [MonitorUuid: Workspace]
    private let previouslyFocused: Workspace
    private(set) var requiresFullRefresh = false
    /// The name of the command that invalidated the scope. Never its arguments
    private(set) var invalidatedBy: String? = nil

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
        if command.canMutateTreeBeyondFocus { invalidate(by: String(describing: command.info.kind)) }
    }

    private func invalidate(by commandName: String) {
        if requiresFullRefresh { return }
        requiresFullRefresh = true
        invalidatedBy = commandName
        signposter.emitEvent("workspaceSwitchScopeInvalidated", "command: \(commandName, privacy: .public)")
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
