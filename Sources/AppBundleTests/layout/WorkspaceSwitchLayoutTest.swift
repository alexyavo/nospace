@testable import AppBundle
import Common
import XCTest

/// A direct workspace switch must only write frames of the windows that change visibility.
/// Unrelated hidden windows (and workspaces on other monitors) must not cost any AX request
@MainActor
final class WorkspaceSwitchLayoutTest: XCTestCase {
    override func setUp() async throws { setUpWorkspacesForTests() }

    private struct World {
        let source: TestWindow
        let destination: TestWindow
        let hidden: [TestWindow]
    }

    /// 'source' is focused and visible. 'destination' and `hiddenCount` other workspaces have one window each, hidden in a corner
    private func setUpHiddenWorld(hiddenCount: Int) async -> World {
        let source = TestWindow.new(id: 1, parent: Workspace.get(byName: "source").rootTilingContainer)
        let destination = TestWindow.new(id: 2, parent: Workspace.get(byName: "destination").rootTilingContainer)
        let hidden = (0 ..< hiddenCount).map { i in
            TestWindow.new(id: UInt32(i + 10), parent: Workspace.get(byName: "aaa-hidden-\(i)").rootTilingContainer)
        }
        assertTrue(Workspace.get(byName: "source").focusWorkspace())
        await refreshModel_nonCancellable() // Settle focus callbacks before the switch
        for window in hidden + [destination] { window.isHiddenInCornerForTest = true }
        for window in hidden + [source, destination] { window.axWrites = [] }
        return World(source: source, destination: destination, hidden: hidden)
    }

    private func switchTo(_ workspace: String, incremental: Bool) async throws {
        try await runLightSession(.hotkeyBinding, .forceRun, workspaceSwitch: incremental) {
            let result = await parseCommand("workspace \(workspace)").cmdOrDie.run(.defaultEnv, .emptyStdin)
            assertEquals(result.exitCode.rawValue, 0)
        }
    }

    private func isFrame(_ write: TestAxWrite) -> Bool {
        if case .frame = write { return true } else { return false }
    }

    func testDirectSwitchWritesFramesOnlyToSourceAndDestinationWindows() async throws {
        let world = await setUpHiddenWorld(hiddenCount: 200)
        try await switchTo("destination", incremental: true)
        XCTAssertEqual(focus.workspace.name, "destination")
        assertEquals(world.source.axWrites, [.hideInCorner])
        assertEquals(world.destination.axWrites.first, .unhideFromCorner)
        assertTrue(world.destination.axWrites.contains(where: isFrame))
        XCTAssertTrue(world.hidden.allSatisfy { $0.axWrites.isEmpty }, "Unrelated hidden windows must not be touched")
        XCTAssertEqual(scheduledRefreshesForTests.count, 1, "Full reconciliation is still scheduled afterwards")
    }

    func testFullRefreshControlRehidesEveryHiddenWindow() async throws {
        // The cost the incremental scope avoids. If this fails, the full path became incremental, too
        let world = await setUpHiddenWorld(hiddenCount: 20)
        try await switchTo("destination", incremental: false)
        XCTAssertEqual(focus.workspace.name, "destination")
        assertEquals(world.source.axWrites, [.hideInCorner])
        assertTrue(world.hidden.allSatisfy { $0.axWrites == [.hideInCorner] })
    }

    func testCycleWindowsOnTheFocusedWorkspaceLaysOutOnlyThatWorkspace() async throws {
        let world = await setUpHiddenWorld(hiddenCount: 50)
        let second = TestWindow.new(id: 3, parent: Workspace.get(byName: "source").rootTilingContainer)
        try await runLightSession(.hotkeyBinding, .forceRun, workspaceSwitch: true) {
            _ = await parseCommand("workspace --cycle-windows source").cmdOrDie.run(.defaultEnv, .emptyStdin)
        }
        assertEquals(focus.windowOrNil?.windowId, 3)
        assertTrue(!world.source.axWrites.isEmpty && world.source.axWrites.allSatisfy(isFrame))
        assertTrue(!second.axWrites.isEmpty && second.axWrites.allSatisfy(isFrame))
        assertTrue(world.destination.axWrites.isEmpty)
        assertTrue(world.hidden.allSatisfy { $0.axWrites.isEmpty })
    }

    func testUnchangedWorkspaceOnAnotherMonitorGetsNoWrites() async throws {
        let left = testMonitor("left", x: 0, isMain: true)
        let right = testMonitor("right", x: 1920)
        unsafe testMonitorInfos = [left, right]
        gcMonitors()
        let world = await setUpHiddenWorld(hiddenCount: 10)
        let unrelated = TestWindow.new(id: 4, parent: Workspace.get(byName: "unrelated").rootTilingContainer)
        assertTrue(left.setActiveWorkspace(Workspace.get(byName: "source")))
        assertTrue(right.setActiveWorkspace(Workspace.get(byName: "unrelated")))
        assertTrue(Workspace.get(byName: "source").focusWorkspace())
        unrelated.axWrites = []

        try await switchTo("destination", incremental: true)
        XCTAssertEqual(left.activeWorkspace.name, "destination")
        XCTAssertEqual(right.activeWorkspace.name, "unrelated")
        XCTAssertTrue(unrelated.axWrites.isEmpty, "The other monitor didn't change")
        assertEquals(world.source.axWrites, [.hideInCorner])
        assertTrue(world.hidden.allSatisfy { $0.axWrites.isEmpty })
    }

    func testCallbackThatMutatesAnotherTreeFallsBackToTheFullLayout() async throws {
        let world = await setUpHiddenWorld(hiddenCount: 10)
        config.onFocusChanged = parseCommand("move-node-to-workspace aaa-hidden-0 --window-id 1").cmdOrDie
        try await switchTo("destination", incremental: true)
        XCTAssertEqual(Window.get(byId: 1)?.nodeWorkspace?.name, "aaa-hidden-0")
        XCTAssertTrue(world.hidden.allSatisfy { $0.axWrites == [.hideInCorner] }, "An invalidated scope must re-hide everything")
    }
}
