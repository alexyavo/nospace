@testable import AppBundle
import Common
import XCTest

@MainActor
final class PersistentStateTest: XCTestCase {
    override func setUp() async throws { setUpWorkspacesForTests() }

    func testRestoreAfterRestart() async throws {
        // The layout before the restart
        Workspace.get(byName: "1").rootTilingContainer.apply {
            TestWindow.new(id: 1, parent: $0)
            TilingContainer.newVTiles(parent: $0, adaptiveWeight: 1).apply {
                TestWindow.new(id: 2, parent: $0)
                TestWindow.new(id: 3, parent: $0)
            }
        }
        Workspace.get(byName: "2").rootTilingContainer.apply {
            TestWindow.new(id: 4, parent: $0)
        }
        let data = try JSONEncoder().encode(FrozenWorld.freeze())

        // After the restart, all the windows are detected on the focused workspace, and window 3 is closed
        let focused = focus.workspace
        for id: UInt32 in [1, 2, 4] {
            Window.get(byId: id).orDie().bind(to: focused.rootTilingContainer, adaptiveWeight: 1, index: INDEX_BIND_LAST)
        }
        Window.get(byId: 3).orDie().unbindFromParent()

        let world = try JSONDecoder().decode(FrozenWorld.self, from: data).filterWindows { Window.get(byId: $0.id) != nil }
        try await restore(world)

        assertEquals(Workspace.get(byName: "1").rootTilingContainer.layoutDescription, .h_tiles([.window(1), .v_tiles([.window(2)])]))
        assertEquals(Workspace.get(byName: "2").rootTilingContainer.layoutDescription, .h_tiles([.window(4)]))
        assertEquals(focused.rootTilingContainer.layoutDescription, .h_tiles([]))
    }

    func testFilterWindowsDropsEmptyContainers() {
        Workspace.get(byName: "1").rootTilingContainer.apply {
            TestWindow.new(id: 1, parent: $0)
            TilingContainer.newVTiles(parent: $0, adaptiveWeight: 1).apply {
                TestWindow.new(id: 2, parent: $0)
                TestWindow.new(id: 3, parent: $0)
            }
        }
        let world = FrozenWorld.freeze().filterWindows { $0.id == 1 }
        assertEquals(world.windowIds, [1])
        let workspace = world.workspaces.first { $0.name == "1" }.orDie()
        assertEquals(workspace.rootTilingNode?.children.count, 1)
    }

    func testLayoutMonitorOrientationIsRestored() async throws {
        let workspace = Workspace.get(byName: "1")
        workspace.rootTilingContainer.apply {
            TestWindow.new(id: 1, parent: $0)
        }
        workspace.layoutMonitorOrientation = .v
        let data = try JSONEncoder().encode(FrozenWorld.freeze())

        workspace.layoutMonitorOrientation = .h
        try await restore(try JSONDecoder().decode(FrozenWorld.self, from: data))
        assertEquals(workspace.layoutMonitorOrientation, .v)
    }

    func testStateFileWithoutMonitorProfilesCanBeRead() throws {
        let json = #"{"version": 1, "displaySetups": {"laptop": {"visibleWorkspaces": {"laptop": "1"}, "workspaceMonitors": {"1": "laptop"}}}}"#
        let state = try JSONDecoder().decode(PersistentState.self, from: Data(json.utf8))
        assertNil(state.monitors)
        assertEquals(state.displaySetups["laptop"]?.visibleWorkspaces, [MonitorUuid("laptop"): "1"])
    }
}
