@testable import AppBundle
import Common
import XCTest

@MainActor
final class MoveWindowsToWorkspaceCommandTest: XCTestCase {
    override func setUp() async throws { setUpWorkspacesForTests() }

    func testParse() {
        assertNil(parseCommand("move-windows-to-workspace --focus-follows-window --fail-if-noop --workspace a b").errorOrNil)
        assertEquals(parseCommand("move-windows-to-workspace").errorOrNil, "ERROR: Argument '<workspace-name>' is mandatory")
    }

    func testLayoutIsMovedToEmptyWorkspace() async {
        let workspaceA = Workspace.get(byName: "a")
        workspaceA.rootTilingContainer.apply {
            TestWindow.new(id: 1, parent: $0)
            TilingContainer.newVTiles(parent: $0, adaptiveWeight: 1).apply {
                assertTrue(TestWindow.new(id: 2, parent: $0).focusWindow())
                TestWindow.new(id: 3, parent: $0)
            }
        }
        workspaceA.layoutMonitorOrientation = .v

        await parseCommand("move-windows-to-workspace b").cmdOrDie.run(.defaultEnv, .emptyStdin)

        assertTrue(workspaceA.isEffectivelyEmpty)
        let workspaceB = Workspace.get(byName: "b")
        assertEquals(workspaceB.rootTilingContainer.layoutDescription, .h_tiles([.window(1), .v_tiles([.window(2), .window(3)])]))
        assertEquals(workspaceB.layoutMonitorOrientation, .v) // The layout is still arranged for the monitor of 'a'
        assertEquals(workspaceB.mostRecentWindowRecursive?.windowId, 2)
        assertEquals(focus.workspace, workspaceA)
    }

    func testMovingToTheSameWorkspaceChangesNothing() async {
        let workspaceA = Workspace.get(byName: "a")
        workspaceA.rootTilingContainer.apply {
            TestWindow.new(id: 1, parent: $0)
            TilingContainer.newVTiles(parent: $0, adaptiveWeight: 1).apply {
                assertTrue(TestWindow.new(id: 2, parent: $0).focusWindow())
                TestWindow.new(id: 3, parent: $0)
            }
        }

        let result = await parseCommand("move-windows-to-workspace a").cmdOrDie.run(.defaultEnv, .emptyStdin)

        assertEquals(result.exitCode.rawValue, 0)
        assertEquals(workspaceA.rootTilingContainer.layoutDescription, .h_tiles([.window(1), .v_tiles([.window(2), .window(3)])]))
        assertEquals(focus.windowOrNil?.windowId, 2)
        assertEquals(await parseCommand("move-windows-to-workspace --fail-if-noop a").cmdOrDie.run(.defaultEnv, .emptyStdin).exitCode.rawValue, 2)
    }

    func testWindowsAreAddedOneByOneToTheSameLayout() async {
        Workspace.get(byName: "a").rootTilingContainer.apply {
            assertTrue(TestWindow.new(id: 1, parent: $0).focusWindow())
            TestWindow.new(id: 2, parent: $0)
        }
        let workspaceB = Workspace.get(byName: "b")
        TestWindow.new(id: 3, parent: workspaceB.rootTilingContainer)

        await parseCommand("move-windows-to-workspace b").cmdOrDie.run(.defaultEnv, .emptyStdin)

        assertEquals(workspaceB.rootTilingContainer.layoutDescription, .h_tiles([.window(3), .window(1), .window(2)]))
    }

    func testWindowsAreAddedAsOneContainerToAnotherLayout() async {
        Workspace.get(byName: "a").rootTilingContainer.apply {
            $0.changeOrientation(.v)
            assertTrue(TestWindow.new(id: 1, parent: $0).focusWindow())
            TestWindow.new(id: 2, parent: $0)
        }
        let workspaceB = Workspace.get(byName: "b")
        TestWindow.new(id: 3, parent: workspaceB.rootTilingContainer)

        await parseCommand("move-windows-to-workspace b").cmdOrDie.run(.defaultEnv, .emptyStdin)

        assertEquals(workspaceB.rootTilingContainer.layoutDescription, .h_tiles([.window(3), .v_tiles([.window(1), .window(2)])]))
    }

    func testFloatingWindowsStayFloating() async {
        let workspaceA = Workspace.get(byName: "a").apply {
            assertTrue(TestWindow.new(id: 1, parent: $0.rootTilingContainer).focusWindow())
            TestWindow.new(id: 2, parent: $0.floatingWindowsContainer)
        }

        await parseCommand("move-windows-to-workspace b").cmdOrDie.run(.defaultEnv, .emptyStdin)

        assertTrue(workspaceA.isEffectivelyEmpty)
        assertEquals(Workspace.get(byName: "b").layoutDescription, .workspace([.h_tiles([.window(1)]), .floatingWindowsContainer([.window(2)])]))
    }

    func testFocusFollowsWindow() async {
        Workspace.get(byName: "a").rootTilingContainer.apply {
            TestWindow.new(id: 1, parent: $0)
            assertTrue(TestWindow.new(id: 2, parent: $0).focusWindow())
        }

        await parseCommand("move-windows-to-workspace --focus-follows-window b").cmdOrDie.run(.defaultEnv, .emptyStdin)

        assertEquals(focus.workspace.name, "b")
        assertEquals(focus.windowOrNil?.windowId, 2)
    }

    func testWindowsOfAnotherWorkspace() async {
        let workspaceA = Workspace.get(byName: "a")
        assertTrue(TestWindow.new(id: 1, parent: workspaceA.rootTilingContainer).focusWindow())
        TestWindow.new(id: 2, parent: Workspace.get(byName: "b").rootTilingContainer)

        await parseCommand("move-windows-to-workspace --workspace b a").cmdOrDie.run(.defaultEnv, .emptyStdin)

        assertEquals(workspaceA.rootTilingContainer.layoutDescription, .h_tiles([.window(1), .window(2)]))
        assertEquals(focus.windowOrNil?.windowId, 1)
    }
}
