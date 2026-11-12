@testable import AppBundle
import Common
import XCTest

@MainActor
final class AppActivationFocusTest: XCTestCase {
    override func setUp() async throws { setUpWorkspacesForTests() }

    private struct World {
        let a: MonitorInfo
        let b: MonitorInfo
        let q: TestWindow
        let w: TestWindow
        let e: TestWindow
    }

    private func setUpWorld() -> World {
        let a = testMonitor("A", x: 0, isMain: true)
        let b = testMonitor("B", x: 1920)
        unsafe testMonitorInfos = [a, b]
        gcMonitors()
        let q = TestWindow.new(id: 1, parent: Workspace.get(byName: "Q").rootTilingContainer)
        let w = TestWindow.new(id: 2, parent: Workspace.get(byName: "W").rootTilingContainer)
        let e = TestWindow.new(id: 3, parent: Workspace.get(byName: "E").rootTilingContainer, app: TestApp(pid: 1))
        assertTrue(a.setActiveWorkspace(Workspace.get(byName: "Q")))
        assertTrue(b.setActiveWorkspace(Workspace.get(byName: "E")))
        assertTrue(b.setActiveWorkspace(Workspace.get(byName: "W")))
        nativeFocus(w)
        nativeFocus(q)
        nativeFocus(e)
        return World(a: a, b: b, q: q, w: w, e: e)
    }

    private func nativeFocus(_ window: TestWindow) {
        window.nativeFocus()
        updateFocusCache(window)
    }

    func testAppSwitchReturnsToLastUsedWindowOnOtherMonitor() {
        let world = setUpWorld()
        assertEquals(world.a.activeWorkspace.name, "Q")
        assertEquals(world.b.activeWorkspace.name, "E")

        nativeFocus(world.w) // macOS chooses the sibling on the currently focused monitor.

        assertEquals(focus.windowOrNil?.windowId, world.q.windowId)
        assertEquals(TestApp.shared.focusedWindow?.windowId, world.q.windowId)
        assertEquals(world.a.activeWorkspace.name, "Q")
        assertEquals(world.b.activeWorkspace.name, "E")
        assertEquals(TestApp.shared.lastFocusedWindowId, world.q.windowId)
    }

    func testRepeatedActivationReportsDoNotRevealTheSiblingWorkspace() {
        let world = setUpWorld()
        nativeFocus(world.w)
        updateFocusCache(world.w) // The corrective native focus is still queued.
        updateFocusCache(nil) // Some apps temporarily report no focused window during activation.
        updateFocusCache(world.w)

        assertEquals(focus.windowOrNil?.windowId, world.q.windowId)
        assertEquals(world.b.activeWorkspace.name, "E")
        updateFocusCache(world.q) // macOS acknowledges the correction.
        assertEquals(focus.windowOrNil?.windowId, world.q.windowId)
    }

    func testActivationCanReportRememberedWindowBeforeSelectingItsSibling() async throws {
        let world = setUpWorld()
        world.q.nativeFocus() // Cmd-Tab initially reports the visible remembered window.
        let selected = try await getNativeFocusedWindowForRefresh(settle: {
            world.w.nativeFocus() // It then chooses the sibling on the current monitor.
        })
        updateFocusCache(selected)
        updateFocusCache(world.w)

        assertEquals(focus.windowOrNil?.windowId, world.q.windowId)
        assertEquals(TestApp.shared.focusedWindow?.windowId, world.q.windowId)
        assertEquals(world.b.activeWorkspace.name, "E")
    }

    func testClickOnVisibleSiblingIsHonoredAndRemembered() {
        let world = setUpWorld()
        assertTrue(world.b.setActiveWorkspace(Workspace.get(byName: "W")))
        nativeFocus(world.w)
        assertEquals(focus.windowOrNil?.windowId, world.w.windowId)
        assertEquals(TestApp.shared.lastFocusedWindowId, world.w.windowId)
    }

    func testWindowSwitchWithinTheSameAppIsHonored() {
        let world = setUpWorld()
        nativeFocus(world.q)
        nativeFocus(world.w)
        assertEquals(focus.windowOrNil?.windowId, world.w.windowId)
        assertEquals(world.b.activeWorkspace.name, "W")
    }

    func testExplicitFocusCommandIsHonoredAndRemembered() async throws {
        let world = setUpWorld()
        try await runLightSession(.hotkeyBinding, .forceRun) {
            let result = await parseCommand("focus --window-id 2").cmdOrDie.run(.defaultEnv, .emptyStdin)
            assertEquals(result.exitCode.rawValue, 0)
        }
        updateFocusCache(world.w)
        assertEquals(focus.windowOrNil?.windowId, world.w.windowId)
        assertEquals(TestApp.shared.lastFocusedWindowId, world.w.windowId)
        assertEquals(TestApp.shared.focusedWindow?.windowId, world.w.windowId)
    }

    func testClosedRememberedWindowFallsBackToNativeFocus() {
        let world = setUpWorld()
        world.q.unbindFromParent()
        nativeFocus(world.w)
        assertEquals(focus.windowOrNil?.windowId, world.w.windowId)
        assertEquals(world.b.activeWorkspace.name, "W")
    }

    func testHiddenRememberedWorkspaceDoesNotOverrideNativeFocus() {
        let world = setUpWorld()
        assertTrue(world.a.setActiveWorkspace(Workspace.get(byName: "other")))
        nativeFocus(world.w)
        assertEquals(focus.windowOrNil?.windowId, world.w.windowId)
        assertEquals(world.a.activeWorkspace.name, "other")
    }

    func testUnconventionalRememberedWindowDoesNotOverrideNativeFocus() {
        let world = setUpWorld()
        world.q.layoutReason = .macos(prevParentKind: .tilingContainer)
        nativeFocus(world.w)
        assertEquals(focus.windowOrNil?.windowId, world.w.windowId)
    }

    func testRememberedWindowMustBelongToTheSameApp() {
        let world = setUpWorld()
        TestApp.shared.lastFocusedWindowId = world.e.windowId
        nativeFocus(world.w)
        assertEquals(focus.windowOrNil?.windowId, world.w.windowId)
    }

    func testFailedNativeRestorationEventuallyFollowsActualFocus() {
        let world = setUpWorld()
        nativeFocus(world.w)
        updateFocusCache(world.w, now: .now.advanced(by: .seconds(2)))
        assertEquals(focus.windowOrNil?.windowId, world.w.windowId)
    }

    func testSwitchToAnotherAppCancelsPendingRestoration() {
        let world = setUpWorld()
        nativeFocus(world.w)
        nativeFocus(world.e)
        assertEquals(focus.windowOrNil?.windowId, world.e.windowId)
        assertEquals(world.b.activeWorkspace.name, "E")
    }

    func testExplicitSelectionCancelsPendingRestoration() async throws {
        let world = setUpWorld()
        nativeFocus(world.w)
        try await runLightSession(.hotkeyBinding, .forceRun) {
            let result = await parseCommand("focus --window-id 2").cmdOrDie.run(.defaultEnv, .emptyStdin)
            assertEquals(result.exitCode.rawValue, 0)
        }
        updateFocusCache(world.w)
        assertEquals(focus.windowOrNil?.windowId, world.w.windowId)
        assertEquals(world.b.activeWorkspace.name, "W")
    }
}
