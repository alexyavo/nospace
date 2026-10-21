import Common
import Foundation
import SwiftUI

@MainActor
public func menuBar(viewModel: TrayMenuModel) -> some Scene { // todo should it be converted to "SwiftUI struct"?
    MenuBarExtra {
        if viewModel.axPermissionStatus == .granted {
            Button(viewModel.isEnabled ? "Disable" : "Enable") {
                Task.startUnstructured {
                    try await runLightSession(.menuBarButton, .forceRun) {
                        _ = await EnableCommand(args: EnableCmdArgs(rawArgs: [], targetState: .toggle))
                            .run(.defaultEnv, .emptyStdin)
                    }
                }
            }.keyboardShortcut("E", modifiers: .command)
            Divider()
            if let token: RunSessionGuard = .isServerEnabled, viewModel.lastReloadConfigContainedWarnings {
                Button {
                    Task.startUnstructured {
                        try await runLightSession(.menuBarButton, token) {
                            let args: ReloadConfigCmdArgs = ReloadConfigCmdArgs(rawArgs: []).copy(\.warningsAsErrors, true)
                            _ = await reloadConfig_nonCancellable(args: args)
                        }
                    }
                } label: {
                    Label("Config contains warnings...", systemImage: "exclamationmark.triangle.fill")
                }
                Divider()
            }
            if let token: RunSessionGuard = .isServerEnabled {
                let rows = windowMenuRows(viewModel)
                ForEach(rows) { row in
                    Button {
                        Task.startUnstructured {
                            try await runLightSession(.menuBarButton, token) {
                                if let window = row.windowId.flatMap({ Window.get(byId: $0) }) {
                                    _ = window.focusWindow()
                                } else {
                                    _ = Workspace.get(byName: row.workspaceName).focusWorkspace()
                                }
                            }
                        }
                    } label: {
                        Text("\(Text(row.workspaceColumn).bold())\(row.title)").font(.system(.body, design: .monospaced))
                    }
                }
                if !rows.isEmpty { Divider() }
            }
        } else {
            Button("AeroSpace requires accessibility permission to move windows") {
                viewModel.axPermissionStatus = .waitingWithPrompt
            }
        }
        Button("Quit \(aeroSpaceAppName)") {
            Task.startUnstructured {
                terminationHandler?.beforeTermination()
                terminateApp()
            }
        }.keyboardShortcut("Q", modifiers: .command)
    } label: {
        switch (viewModel.axPermissionStatus, viewModel.isEnabled) {
            case (.granted, true):
                MenuBarLabel().environmentObject(viewModel)
            case (.granted, false):
                Image(systemName: "pause.circle.fill")
                    .resizable()
                    .aspectRatio(contentMode: .fit)
            case (_, _):
                Image(systemName: "exclamationmark.triangle.fill")
                    .resizable()
                    .aspectRatio(contentMode: .fit)
        }
    }
}

struct WindowMenuRow: Identifiable {
    let id: String
    /// Bold in the menu: "→ A  " on the first row of the focused workspace, blank on the other rows of a workspace
    let workspaceColumn: String
    let title: String
    let workspaceName: String
    let windowId: UInt32?
    var text: String { workspaceColumn + title }
}

/// One row per window: the workspace name is on the row of its first window, the arrow marks the focused workspace.
/// Empty workspaces get a row of their own
///   → A  Waterfox — GitHub
///        Waterfox — Inbox
///     Q  WezTerm — tmux: main
@MainActor
func windowMenuRows(_ viewModel: TrayMenuModel) -> [WindowMenuRow] {
    let nameWidth = viewModel.workspaces.map(\.name.count).max() ?? 0
    return viewModel.workspaces.flatMap { workspace -> [WindowMenuRow] in
        let marker = workspace.isFocused ? "→ " : "  "
        if workspace.windows.isEmpty {
            return [WindowMenuRow(id: "workspace " + workspace.name, workspaceColumn: marker + workspace.name, title: "", workspaceName: workspace.name, windowId: nil)]
        }
        return workspace.windows.enumerated().map { index, window in
            let column = index == 0
                ? marker + workspace.name.padding(toLength: nameWidth, withPad: " ", startingAt: 0)
                : String(repeating: " ", count: marker.count + nameWidth)
            return WindowMenuRow(
                id: "window \(window.windowId)",
                workspaceColumn: column + "  ",
                title: menuWindowTitle(appName: window.appName, title: viewModel.windowTitles[window.windowId]),
                workspaceName: workspace.name,
                windowId: window.windowId,
            )
        }
    }
}

private let maxMenuWindowTitleLength = 60

/// "Waterfox — GitHub". Drops the app name that many apps add to their window titles: "GitHub - Google Chrome"
func menuWindowTitle(appName: String, title: String?) -> String {
    var title = title ?? ""
    if !appName.isEmpty {
        for separator in [" - ", " — ", " – "] {
            if title.hasSuffix(separator + appName) { title = String(title.dropLast(separator.count + appName.count)) }
            if title.hasPrefix(appName + separator) { title = String(title.dropFirst(appName.count + separator.count)) }
        }
    }
    let text = title.isEmpty || title == appName ? appName : "\(appName) — \(title)"
    return text.count > maxMenuWindowTitleLength ? String(text.prefix(maxMenuWindowTitleLength - 1)) + "…" : text
}

@MainActor @ViewBuilder
func openConfigButton(showShortcutGroup: Bool = false) -> some View {
    let editor = getTextEditorToOpenConfig()
    let button = Button("Open config in '\(editor.lastPathComponent)'") {
        let fallbackConfig: URL = FileManager.default.homeDirectoryForCurrentUser.appending(path: configDotfileName)
        switch findCustomConfigUrl() {
            case .file(let url):
                url.open(with: editor)
            case .noCustomConfigExists:
                _ = try? FileManager.default.copyItem(atPath: defaultConfigUrl.path, toPath: fallbackConfig.path)
                fallbackConfig.open(with: editor)
            case .ambiguousConfigError:
                fallbackConfig.open(with: editor)
        }
    }.keyboardShortcut(",", modifiers: .command)
    switch showShortcutGroup {
        case true: shortcutGroup(label: Text("⌘ ,"), content: button)
        case false: button
    }
}

@MainActor @ViewBuilder
func reloadConfigButton(showShortcutGroup: Bool = false, warningsAsErrors: Bool) -> some View {
    if let token: RunSessionGuard = .isServerEnabled {
        let button = Button("Reload config") {
            Task.startUnstructured {
                try await runLightSession(.menuBarButton, token) {
                    let args: ReloadConfigCmdArgs = ReloadConfigCmdArgs(rawArgs: []).copy(\.warningsAsErrors, warningsAsErrors)
                    _ = await reloadConfig_nonCancellable(args: args)
                }
            }
        }.keyboardShortcut("R", modifiers: .command)
        switch showShortcutGroup {
            case true: shortcutGroup(label: Text("⌘ R"), content: button)
            case false: button
        }
    }
}

func shortcutGroup(label: some View, content: some View) -> some View {
    GroupBox {
        VStack(alignment: .trailing, spacing: 6) {
            label
                .foregroundStyle(Color.secondary)
            content
        }
    }
}

func getTextEditorToOpenConfig() -> URL {
    NSWorkspace.shared.urlForApplication(toOpen: findCustomConfigUrl().urlOrNil ?? defaultConfigUrl)?
        .takeIf { $0.lastPathComponent != "Xcode.app" } // Blacklist Xcode. It is too heavy to open plain text files
        ?? URL(filePath: "/System/Applications/TextEdit.app")
}
