@testable import AppBundle
import Common
import XCTest

@MainActor
final class WorkspaceSwitchScopeTest: XCTestCase {
    override func setUp() async throws { setUpWorkspacesForTests() }

    func testHiddenWindowsAndWorkspacesAreOutsideSwitchScope() async {
        let source = Workspace.get(byName: "source")
        let destination = Workspace.get(byName: "destination")
        TestWindow.new(id: 1, parent: source.rootTilingContainer)
        TestWindow.new(id: 2, parent: destination.rootTilingContainer)
        assertTrue(source.focusWorkspace())
        // The alphabetically earlier hidden workspaces delayed outgoing window hiding before.
        for i in 0 ..< 200 {
            let hidden = Workspace.get(byName: "aaa-hidden-\(i)")
            TestWindow.new(id: UInt32(i + 10), parent: hidden.rootTilingContainer)
        }
        let scope = WorkspaceSwitchScope()
        await $workspaceSwitchScope.withValue(scope) {
            let result = await parseCommand("workspace destination").cmdOrDie.run(.defaultEnv, .emptyStdin)
            assertEquals(result.exitCode.rawValue, 0)
        }
        assertEquals(scope.affectedWorkspaces, Set([source, destination]))
        assertFalse(scope.requiresFullRefresh)
    }

    func testCallbackThatMutatesAnotherWorkspaceFallsBackToFullRefresh() async {
        let source = Workspace.get(byName: "source")
        TestWindow.new(id: 1, parent: source.rootTilingContainer)
        assertTrue(source.focusWorkspace())
        await refreshModel_nonCancellable()
        config.onFocusChanged = parseCommand("move-node-to-workspace hidden --window-id 1").cmdOrDie
        let scope = WorkspaceSwitchScope()
        await $workspaceSwitchScope.withValue(scope) {
            _ = await parseCommand("workspace destination").cmdOrDie.run(.defaultEnv, .emptyStdin)
        }
        assertTrue(scope.requiresFullRefresh)
        assertEquals(Window.get(byId: 1)?.nodeWorkspace?.name, "hidden")
    }

    func testEmptyWorkspaceMovingBetweenMonitorsKeepsBothOutgoingWorkspacesInScope() async {
        let left = testMonitor("left", x: 0, isMain: true)
        let right = testMonitor("right", x: 1920)
        unsafe testMonitorInfos = [left, right]
        gcMonitors()
        let source = Workspace.get(byName: "source")
        let destination = Workspace.get(byName: "destination")
        assertTrue(left.setActiveWorkspace(source))
        assertTrue(right.setActiveWorkspace(destination))
        assertTrue(source.focusWorkspace())
        let scope = WorkspaceSwitchScope()
        await $workspaceSwitchScope.withValue(scope) {
            _ = await parseCommand("workspace destination").cmdOrDie.run(.defaultEnv, .emptyStdin)
        }
        assertEquals(left.activeWorkspace, destination)
        assertTrue(scope.affectedWorkspaces.contains(source))
        assertTrue(scope.affectedWorkspaces.contains(destination))
        assertTrue(scope.affectedWorkspaces.contains(right.activeWorkspace))
    }

    func testOnlySingleDirectSelectionsUseIncrementalEntryPoint() {
        for command in ["workspace A", "workspace --cycle-windows A", "workspace --auto-back-and-forth A", "workspace-back-and-forth"] {
            assertTrue(parseCommand(command).cmdOrDie.isDirectWorkspaceSelection)
        }
        for command in ["workspace next", "workspace A; move right", "move-node-to-workspace A"] {
            assertFalse(parseCommand(command).cmdOrDie.isDirectWorkspaceSelection)
        }
    }

    func testOnlyCommandsThatCantMutateTreesKeepTheScope() {
        for command in ["workspace A", "workspace next", "workspace-back-and-forth", "move-mouse monitor-lazy-center", "exec-and-forget true"] {
            let scope = WorkspaceSwitchScope()
            scope.willRun(parseCommand(command).cmdOrDie.flatten()[0])
            XCTAssertFalse(scope.requiresFullRefresh, command)
            XCTAssertNil(scope.invalidatedBy, command)
        }
        for command in ["move-node-to-workspace A", "layout floating", "close", "move left", "reload-config", "enable off", "resize smart +50"] {
            let scope = WorkspaceSwitchScope()
            scope.willRun(parseCommand(command).cmdOrDie.flatten()[0])
            XCTAssertTrue(scope.requiresFullRefresh, command)
            XCTAssertNotNil(scope.invalidatedBy, command)
        }
    }

    func testUnchangedWorkspaceOnAnotherMonitorIsNotLaidOut() async {
        let left = testMonitor("left", x: 0, isMain: true)
        let right = testMonitor("right", x: 1920)
        unsafe testMonitorInfos = [left, right]
        gcMonitors()
        let source = Workspace.get(byName: "source")
        let destination = Workspace.get(byName: "destination")
        let unrelated = Workspace.get(byName: "unrelated")
        TestWindow.new(id: 1, parent: source.rootTilingContainer)
        TestWindow.new(id: 2, parent: destination.rootTilingContainer)
        assertTrue(left.setActiveWorkspace(source))
        assertTrue(right.setActiveWorkspace(unrelated))
        assertTrue(source.focusWorkspace())
        let scope = WorkspaceSwitchScope()
        await $workspaceSwitchScope.withValue(scope) {
            _ = await parseCommand("workspace destination").cmdOrDie.run(.defaultEnv, .emptyStdin)
        }
        assertEquals(scope.affectedWorkspaces, Set([source, destination]))
        assertEquals(right.activeWorkspace, unrelated)
    }
}
