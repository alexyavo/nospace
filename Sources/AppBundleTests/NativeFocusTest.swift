@testable import AppBundle
import Common
import XCTest

@MainActor
final class NativeFocusTest: XCTestCase {
    override func setUp() async throws { setUpWorkspacesForTests() }

    private struct World {
        let left: MonitorInfo
        let right: MonitorInfo
        let leftWindow: TestWindow
        let rightWindow: TestWindow
    }

    private func setUpWorld() -> World {
        let left = testMonitor("left", x: 0, isMain: true)
        let right = testMonitor("right", x: 1920)
        unsafe testMonitorInfos = [left, right]
        gcMonitors()
        let leftWindow = TestWindow.new(id: 1, parent: Workspace.get(byName: "left-app").rootTilingContainer)
        let rightWindow = TestWindow.new(id: 2, parent: Workspace.get(byName: "right-app").rootTilingContainer)
        assertTrue(left.setActiveWorkspace(Workspace.get(byName: "left-app")))
        assertTrue(right.setActiveWorkspace(Workspace.get(byName: "right-app")))
        assertTrue(left.setActiveWorkspace(Workspace.get(byName: "left-visible")))
        assertTrue(right.setActiveWorkspace(Workspace.get(byName: "right-visible")))
        assertTrue(Workspace.get(byName: "left-visible").focusWorkspace())
        return World(left: left, right: right, leftWindow: leftWindow, rightWindow: rightWindow)
    }

    func testAppActivationOnlyRevealsTheFinalWindowsWorkspace() async throws {
        let world = setUpWorld()
        // One app reports a window on the left monitor before settling on its window on the right.
        var reported: Window? = world.leftWindow
        var waits = 0
        let selected = try await getNativeFocusedWindowForRefresh(read: { reported }, settle: {
            waits += 1
            assertEquals(world.left.activeWorkspace.name, "left-visible")
            assertEquals(world.right.activeWorkspace.name, "right-visible")
            reported = world.rightWindow
        })
        if let selected { followNativeFocus(selected) }

        assertEquals(waits, 2) // The replacement window must also settle before it is followed.
        assertEquals(focus.windowOrNil?.windowId, world.rightWindow.windowId)
        assertEquals(world.left.activeWorkspace.name, "left-visible")
        assertEquals(world.right.activeWorkspace.name, "right-app")
    }

    func testStableHiddenWindowIsRevealedAfterOneWait() async throws {
        let world = setUpWorld()
        var waits = 0
        let selected = try await getNativeFocusedWindowForRefresh(read: { world.leftWindow }, settle: { waits += 1 })
        if let selected { followNativeFocus(selected) }

        assertEquals(waits, 1)
        assertEquals(world.left.activeWorkspace.name, "left-app")
        assertEquals(world.right.activeWorkspace.name, "right-visible")
    }

    func testActivationThatSettlesOnAVisibleWindowDoesNotSwitchEitherMonitor() async throws {
        let world = setUpWorld()
        assertTrue(world.right.setActiveWorkspace(Workspace.get(byName: "right-app")))
        var reported: Window? = world.leftWindow
        let selected = try await getNativeFocusedWindowForRefresh(read: { reported }, settle: { reported = world.rightWindow })
        if let selected { followNativeFocus(selected) }

        assertEquals(focus.windowOrNil?.windowId, world.rightWindow.windowId)
        assertEquals(world.left.activeWorkspace.name, "left-visible")
        assertEquals(world.right.activeWorkspace.name, "right-app")
    }

    func testWindowLosingFocusWhileSettlingDoesNotRevealItsWorkspace() async throws {
        let world = setUpWorld()
        var reported: Window? = world.leftWindow
        let selected = try await getNativeFocusedWindowForRefresh(read: { reported }, settle: { reported = nil })

        assertNil(selected)
        assertEquals(world.left.activeWorkspace.name, "left-visible")
        assertEquals(world.right.activeWorkspace.name, "right-visible")
    }

    func testVisibleWindowOfActiveAppDoesNotWait() async throws {
        let world = setUpWorld()
        assertTrue(world.left.setActiveWorkspace(Workspace.get(byName: "left-app")))
        assertTrue(world.leftWindow.focusWindow())
        let selected = try await getNativeFocusedWindowForRefresh(read: { world.leftWindow }, settle: { XCTFail("Visible windows must not wait") })
        assertEquals(selected?.windowId, world.leftWindow.windowId)
    }

    func testSingleMonitorDoesNotWait() async throws {
        let window = TestWindow.new(id: 1, parent: Workspace.get(byName: "hidden").rootTilingContainer)
        let selected = try await getNativeFocusedWindowForRefresh(read: { window }, settle: { XCTFail("Single-monitor focus must not wait") })
        assertEquals(selected?.windowId, window.windowId)
    }

    func testCancelledReadCannotRevealAWorkspace() async throws {
        let world = setUpWorld()
        for readToCancel in [1, 2] {
            let readStarted = AwaitableOneTimeBroadcastLatch()
            let finishRead = AwaitableOneTimeBroadcastLatch()
            var reads = 0
            let task = Task.startUnstructured { @MainActor in
                let selected = try await getNativeFocusedWindowForRefresh(read: {
                    reads += 1
                    if reads == readToCancel {
                        await readStarted.signalToAll()
                        // Model an AX request that returns after its refresh was cancelled.
                        try? await finishRead.await()
                    }
                    return world.leftWindow
                }, settle: {})
                if let selected { followNativeFocus(selected) }
            }
            try await readStarted.await()
            task.cancel()
            await finishRead.signalToAll()
            do {
                try await task.value
                XCTFail("A cancelled focus read must be discarded")
            } catch is CancellationError {}

            assertEquals(world.left.activeWorkspace.name, "left-visible")
            assertEquals(world.right.activeWorkspace.name, "right-visible")
        }
    }
}
