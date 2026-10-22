import Common

struct MoveWindowsToWorkspaceCommand: Command {
    let args: MoveWindowsToWorkspaceCmdArgs
    /*conforms*/ let shouldResetClosedWindowsCache = true

    func run(_ env: CmdEnv, _ io: CmdIo) -> BinaryExitCode {
        guard let target = args.resolveTargetOrReportError(env, io) else { return .fail }
        let sourceWorkspace = target.workspace
        let targetWorkspace = Workspace.get(byName: args.target.val.raw)
        let noopReason: String? = if sourceWorkspace == targetWorkspace {
            "The windows already belong to workspace '\(targetWorkspace.name)'"
        } else if sourceWorkspace.allLeafWindowsRecursive.isEmpty {
            "Workspace '\(sourceWorkspace.name)' has no windows"
        } else {
            nil
        }
        if let noopReason {
            return switch args.failIfNoop {
                case true: .fail
                case false: .succ(io.err("\(noopReason). Tip: use --fail-if-noop to exit with non-zero code"))
            }
        }
        moveAllWindows(from: sourceWorkspace, to: targetWorkspace)
        // The window that was focused on the source workspace becomes focused on the target workspace
        target.windowOrNil?.markAsMostRecentChild()
        return .from(bool: args.focusFollowsWindow ? (target.windowOrNil?.focusWindow() ?? targetWorkspace.focusWorkspace()) : true)
    }
}

/// The tiling layout is kept. On an empty workspace, it's moved as it is. Otherwise, the windows are added after the
/// windows of the workspace: one by one if both layouts are the same, or else together, as one container
@MainActor
private func moveAllWindows(from source: Workspace, to target: Workspace) {
    let sourceRoot = source.rootTilingContainer
    let targetRoot = target.rootTilingContainer
    if sourceRoot.children.isEmpty {
        // Only floating, fullscreen and hidden windows
    } else if targetRoot.children.isEmpty {
        targetRoot.unbindFromParent()
        sourceRoot.bind(to: target, adaptiveWeight: WEIGHT_AUTO, index: INDEX_BIND_LAST)
        // The layout is arranged for the monitor of the source workspace
        target.layoutMonitorOrientation = source.layoutMonitorOrientation
    } else if sourceRoot.children.count == 1 ||
        sourceRoot.orientation == targetRoot.orientation && sourceRoot.layout == targetRoot.layout
    {
        for child in sourceRoot.children {
            child.bind(to: targetRoot, adaptiveWeight: WEIGHT_AUTO, index: INDEX_BIND_LAST)
        }
    } else {
        sourceRoot.bind(to: targetRoot, adaptiveWeight: WEIGHT_AUTO, index: INDEX_BIND_LAST)
    }
    for window in source.floatingWindows {
        window.bind(to: target.floatingWindowsContainer, adaptiveWeight: WEIGHT_AUTO, index: INDEX_BIND_LAST)
    }
    for window in source.macOsNativeFullscreenWindowsContainer.children {
        window.bind(to: target.macOsNativeFullscreenWindowsContainer, adaptiveWeight: WEIGHT_DOESNT_MATTER, index: INDEX_BIND_LAST)
    }
    for window in source.macOsNativeHiddenAppsWindowsContainer.children {
        window.bind(to: target.macOsNativeHiddenAppsWindowsContainer, adaptiveWeight: WEIGHT_DOESNT_MATTER, index: INDEX_BIND_LAST)
    }
}
