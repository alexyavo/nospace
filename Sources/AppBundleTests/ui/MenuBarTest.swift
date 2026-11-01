@testable import AppBundle
import Common
import XCTest

@MainActor
final class MenuBarTest: XCTestCase {
    override func setUp() async throws { setUpWorkspacesForTests() }

    func testEmptyWorkspacesAreHiddenByDefault() {
        Workspace.get(byName: "a").rootTilingContainer.apply {
            TestWindow.new(id: 1, parent: $0)
        }
        _ = Workspace.get(byName: "b")
        assertTrue(Workspace.get(byName: "c").focusWorkspace())

        updateTrayText()
        assertEquals(TrayMenuModel.shared.workspaces.map(\.name), ["a", "c"])

        config.showEmptyWorkspacesInMenu = true
        updateTrayText()
        assertTrue(TrayMenuModel.shared.workspaces.map(\.name).contains("b"))
    }

    func testUnchangedRefreshDoesNotPublishMenuUpdates() {
        updateTrayText()
        var changes = 0
        let subscription = TrayMenuModel.shared.objectWillChange.sink { changes += 1 }
        updateTrayText()
        updateTrayText()
        assertEquals(changes, 0)
        subscription.cancel()
    }

    func testSwitchCanUpdateLabelBeforeRebuildingWindowMenu() {
        assertTrue(Workspace.get(byName: "a").focusWorkspace())
        updateTrayText()
        let previousRows = TrayMenuModel.shared.workspaces
        assertTrue(Workspace.get(byName: "b").focusWorkspace())
        updateTrayText(refreshWorkspaceMenu: false)
        assertEquals(TrayMenuModel.shared.trayItems.first { $0.type == .workspace }?.name, "b")
        assertEquals(TrayMenuModel.shared.workspaces, previousRows)

        // Opening the menu, or completing reconciliation, rebuilds it from current state.
        updateTrayText()
        assertEquals(TrayMenuModel.shared.workspaces.first { $0.isFocused }?.name, "b")
    }

    func testOneRowPerWindow() {
        Workspace.get(byName: "a").rootTilingContainer.apply {
            TestWindow.new(id: 1, parent: $0)
            assertTrue(TestWindow.new(id: 2, parent: $0).focusWindow())
        }
        Workspace.get(byName: "bb").rootTilingContainer.apply {
            TestWindow.new(id: 3, parent: $0)
        }
        updateTrayText()
        let model = TrayMenuModel.shared
        model.windowTitles = [1: "Inbox", 2: "GitHub"]
        let app = TestApp.shared.name.orDie()

        let rows = windowMenuRows(model)
        // The arrow is on the row with the workspace name, even though the second window is focused
        assertEquals(rows.map(\.text), ["→ a   \(app) — Inbox", "      \(app) — GitHub", "  bb  \(app)"])
        assertEquals(rows.map(\.windowId), [1, 2, 3])
    }

    func testMenuWindowTitle() {
        assertEquals(menuWindowTitle(appName: "Google Chrome", title: "GitHub - Google Chrome"), "Google Chrome — GitHub")
        assertEquals(menuWindowTitle(appName: "MongoDB Compass", title: "MongoDB Compass - cluster0"), "MongoDB Compass — cluster0")
        assertEquals(menuWindowTitle(appName: "Spotify", title: "Spotify"), "Spotify")
        assertEquals(menuWindowTitle(appName: "WezTerm", title: nil), "WezTerm")
        assertEquals(menuWindowTitle(appName: "WezTerm", title: "tmux: main"), "WezTerm — tmux: main")
        let long = menuWindowTitle(appName: "Waterfox", title: String(repeating: "x", count: 100))
        assertEquals(long.count, 60)
        assertTrue(long.hasSuffix("…"))
    }
}
