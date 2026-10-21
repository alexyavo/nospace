import Common

extension Workspace {
    @MainActor var rootTilingContainer: TilingContainer {
        let containers = children.filterIsInstance(of: TilingContainer.self)
        switch containers.count {
            case 0:
                let monitorOrientation = workspaceMonitor.orientation
                let orientation: Orientation = switch config.defaultRootContainerOrientation {
                    case .horizontal: .h
                    case .vertical: .v
                    case .auto: monitorOrientation
                }
                layoutMonitorOrientation = monitorOrientation
                return TilingContainer(parent: self, adaptiveWeight: 1, orientation, config.defaultRootContainerLayout, index: INDEX_BIND_LAST)
            case 1:
                return containers.singleOrNil().orDie()
            default:
                return mergeContainers(containers, "Workspace must contain zero or one tiling container as its child")
        }
    }

    /// The tiling layout is arranged for a wide or for a tall monitor. When the workspace is displayed on a monitor of the
    /// other kind (e.g. it's moved from a regular monitor to a vertical one), the layout is transposed: windows side by
    /// side get stacked top to bottom, the leftmost window becomes the topmost one, and vice versa.
    /// A layout that already fits the new monitor (e.g. windows stacked top to bottom on a wide monitor) is left alone
    @MainActor
    func fitLayoutOrientation(to monitor: MonitorInfo) {
        let root = rootTilingContainer // Creates the root container for the monitor if there is none
        if config.adaptLayoutToMonitorOrientation,
           let layoutMonitorOrientation, layoutMonitorOrientation != monitor.orientation,
           root.orientation != monitor.orientation
        {
            root.transpose()
        }
        // Even if the feature is off, so that turning it on doesn't transpose layouts arranged while it was off
        layoutMonitorOrientation = monitor.orientation
    }

    @MainActor
    var floatingWindows: [Window] {
        floatingWindowsContainer.children.filterIsInstance(of: Window.self)
    }

    @MainActor
    var floatingWindowsContainer: FloatingWindowsContainer {
        let containers = children.filterIsInstance(of: FloatingWindowsContainer.self)
        return switch containers.count {
            case 0: FloatingWindowsContainer(parent: self)
            case 1: containers.singleOrNil().orDie()
            default: mergeContainers(containers, "Workspace must contain zero or one FloatingWindowsContainer")
        }
    }

    @MainActor var macOsNativeFullscreenWindowsContainer: MacosFullscreenWindowsContainer {
        let containers = children.filterIsInstance(of: MacosFullscreenWindowsContainer.self)
        return switch containers.count {
            case 0: MacosFullscreenWindowsContainer(parent: self)
            case 1: containers.singleOrNil().orDie()
            default: mergeContainers(containers, "Workspace must contain zero or one MacosFullscreenWindowsContainer")
        }
    }

    @MainActor var macOsNativeHiddenAppsWindowsContainer: MacosHiddenAppsWindowsContainer {
        let containers = children.filterIsInstance(of: MacosHiddenAppsWindowsContainer.self)
        return switch containers.count {
            case 0: MacosHiddenAppsWindowsContainer(parent: self)
            case 1: containers.singleOrNil().orDie()
            default: mergeContainers(containers, "Workspace must contain zero or one MacosHiddenAppsWindowsContainer")
        }
    }

    @MainActor var forceAssignedMonitor: MonitorInfo? {
        guard let monitorDescriptions = config.workspaceToMonitorForceAssignment[name] else { return nil }
        let sortedMonitors = sortedMonitorInfos
        return monitorDescriptions.lazy
            .compactMap { $0.resolveMonitor(sortedMonitors: sortedMonitors) }
            .first
    }
}

/// Rebuilds the broken tree: moves the children of the duplicate containers into the first container
@MainActor
private func mergeContainers<T: NonLeafTreeNodeObject>(_ containers: [T], _ bug: String) -> T {
    recoverFromBug(bug)
    let first = containers.first.orDie()
    for duplicate in containers.dropFirst() {
        for child in duplicate.children {
            child.bind(to: first, adaptiveWeight: WEIGHT_AUTO, index: INDEX_BIND_LAST)
        }
        duplicate.unbindFromParent()
    }
    return first
}
