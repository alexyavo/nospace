import AppKit
import Common

public final class TrayMenuModel: ObservableObject {
    @MainActor public static let shared = TrayMenuModel()

    private init() {}

    @Published var trayText: String = ""
    @Published var trayItems: [TrayItem] = []
    /// Is "layouting" enabled
    @Published var isEnabled: Bool = true
    @Published var workspaces: [WorkspaceViewModel] = []
    @Published var windowTitles: [UInt32: String] = [:]
    @Published var lastReloadConfigContainedWarnings: Bool = false
    @Published var axPermissionStatus: AxPermissionStatus = .waitingWithPrompt
}

enum AxPermissionStatus: Equatable {
    case granted
    case waiting
    case waitingWithPrompt
}

@MainActor func updateTrayText(refreshWorkspaceMenu: Bool = true) {
    let sortedMonitors = sortedMonitorInfos
    let focus = focus
    let trayText = (activeMode?.takeIf { $0 != mainModeId }?.first.map { "(\($0.uppercased())) " } ?? "") +
        sortedMonitors
        .map {
            let hasFullscreenWindows = $0.activeWorkspace.allLeafWindowsRecursive.contains { $0.isFullscreen }
            let activeWorkspaceName = hasFullscreenWindows ? "[\($0.activeWorkspace.name)]" : $0.activeWorkspace.name
            return ($0.activeWorkspace == focus.workspace && sortedMonitors.count > 1 ? "*" : "") + activeWorkspaceName
        }
        .joined(separator: " │ ")
    if TrayMenuModel.shared.trayText != trayText { TrayMenuModel.shared.trayText = trayText }
    if refreshWorkspaceMenu {
        let workspaces: [WorkspaceViewModel] = Workspace.all.compactMap { workspace in
            let windows = workspace.allLeafWindowsRecursive.map {
                WindowViewModel(windowId: $0.windowId, appName: $0.app.name ?? "")
            }
            let isFocused = focus.workspace == workspace
            if windows.isEmpty && !isFocused && !config.showEmptyWorkspacesInMenu { return nil }
            return WorkspaceViewModel(name: workspace.name, isFocused: isFocused, windows: windows)
        }
        if TrayMenuModel.shared.workspaces != workspaces { TrayMenuModel.shared.workspaces = workspaces }
    }
    scheduleMenuWindowTitlesRefresh()
    var items = sortedMonitors.map {
        let hasFullscreenWindows = $0.activeWorkspace.allLeafWindowsRecursive.contains { $0.isFullscreen }
        return TrayItem(
            type: .workspace,
            name: $0.activeWorkspace.name,
            isActive: $0.activeWorkspace == focus.workspace,
            hasFullscreenWindows: hasFullscreenWindows,
        )
    }
    let mode = activeMode?.takeIf { $0 != mainModeId }?.first.map {
        TrayItem(type: .mode, name: $0.uppercased(), isActive: true, hasFullscreenWindows: false)
    }
    if let mode {
        items.insert(mode, at: 0)
    }
    if TrayMenuModel.shared.trayItems != items { TrayMenuModel.shared.trayItems = items }
}

struct WorkspaceViewModel: Hashable {
    let name: String
    let isFocused: Bool
    let windows: [WindowViewModel]
}

struct WindowViewModel: Hashable {
    let windowId: UInt32
    let appName: String
}

@MainActor private var windowTitlesTask: Task<(), any Error>? = nil

/// Window titles are AX calls, so the menu shows cached titles.
/// Titles change without events that AeroSpace observes (e.g. switching a browser tab or a tmux session),
/// so they are refreshed a second after every refresh session, and right away when the menu opens
@MainActor func scheduleMenuWindowTitlesRefresh(after delay: Duration = .seconds(1)) {
    if isUnitTest || delay > .zero && windowTitlesTask != nil { return }
    windowTitlesTask?.cancel()
    windowTitlesTask = Task.startUnstructured { @MainActor in
        try await Task.sleep(for: delay)
        windowTitlesTask = nil
        var titles: [UInt32: String] = [:]
        for window in Workspace.all.flatMap(\.allLeafWindowsRecursive) {
            titles[window.windowId] = try? await window.getTitle(.cancellable)
        }
        if TrayMenuModel.shared.windowTitles != titles {
            TrayMenuModel.shared.windowTitles = titles
        }
    }
}

enum TrayItemType: String, Hashable {
    case mode
    case workspace
}

private let validLetters = "A" ... "Z"

struct TrayItem: Hashable, Identifiable {
    let type: TrayItemType
    let name: String
    let isActive: Bool
    let hasFullscreenWindows: Bool
    var systemImageName: String? {
        // System image type is only valid for numbers 0 to 50 and single capital char workspace name
        switch Int(name) {
            case let number?: if !(0 ... 50).contains(number) { return nil }
            case nil where name.count == 1: if !validLetters.contains(name) { return nil }
            default: return nil
        }
        let lowercasedName = name.lowercased()
        return switch type {
            case .mode: "\(lowercasedName).circle"
            case .workspace where isActive: "\(lowercasedName).square.fill"
            case .workspace: "\(lowercasedName).square"
        }
    }
    var id: String {
        return type.rawValue + name
    }
}
