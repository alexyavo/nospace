@testable import AppBundle
import Common
import XCTest

@MainActor
final class WindowLaunchTest: XCTestCase {
    override func setUp() async throws { setUpWorkspacesForTests() }

    private let appBundleId = "bobko.AeroSpace.test-app"

    private func setUpWorld() -> (source: TestWindow, existing: TestWindow) {
        let left = testMonitor("left", x: 0, isMain: true)
        let right = testMonitor("right", x: 1920)
        unsafe testMonitorInfos = [left, right]
        gcMonitors()
        let source = TestWindow.new(id: 1, parent: Workspace.get(byName: "X").rootTilingContainer, app: TestApp(pid: 1, appBundleId: "other-app"))
        let existing = TestWindow.new(id: 2, parent: Workspace.get(byName: "Q").rootTilingContainer)
        assertTrue(left.setActiveWorkspace(Workspace.get(byName: "X")))
        assertTrue(right.setActiveWorkspace(Workspace.get(byName: "Q")))
        assertTrue(source.focusWindow())
        updateFocusCache(source)
        return (source, existing)
    }

    func testLaunchKeepsSourceWorkspaceUntilNewWindowTakesFocus() {
        let world = setUpWorld()
        beginWindowLaunch(appBundleId: appBundleId)

        // WezTerm activates its existing window on the other monitor before creating a new one.
        updateFocusCache(world.existing)
        updateFocusCache(nil)
        updateFocusCache(world.existing)
        assertEquals(focus.windowOrNil?.windowId, world.source.windowId)
        let workspace = workspaceForWindowLaunch(windowId: 3, appBundleId: appBundleId).orDie()
        assertEquals(workspace.name, "X")
        let created = TestWindow.new(id: 3, parent: workspace.rootTilingContainer)

        updateFocusCache(world.existing) // An old AX report can arrive after registration.
        assertEquals(focus.workspace.name, "X")
        finishWindowLaunch(created)
        assertEquals(focus.windowOrNil?.windowId, created.windowId)
        assertEquals(TestApp.shared.focusedWindow?.windowId, created.windowId)
        updateFocusCache(world.existing) // Raising the new window is asynchronous.
        assertEquals(focus.windowOrNil?.windowId, created.windowId)
        updateFocusCache(created)
        assertEquals(focus.windowOrNil?.windowId, created.windowId)

        // Once the new window is focused, normal app/window switching resumes.
        updateFocusCache(world.existing)
        assertEquals(focus.workspace.name, "Q")
    }

    func testUnrelatedWindowDoesNotConsumeLaunch() {
        let world = setUpWorld()
        beginWindowLaunch(appBundleId: appBundleId)
        assertNil(workspaceForWindowLaunch(windowId: 3, appBundleId: "unrelated-app"))
        assertNil(workspaceForWindowLaunch(windowId: 3, appBundleId: nil))
        updateFocusCache(world.existing)
        assertEquals(focus.workspace.name, "X")
        assertEquals(workspaceForWindowLaunch(windowId: 4, appBundleId: appBundleId)?.name, "X")
        assertNil(workspaceForWindowLaunch(windowId: 5, appBundleId: appBundleId))
    }

    func testExplicitWorkspaceChangeCancelsLaunch() {
        let world = setUpWorld()
        beginWindowLaunch(appBundleId: appBundleId)
        assertTrue(Workspace.get(byName: "W").focusWorkspace())
        assertNil(workspaceForWindowLaunch(windowId: 3, appBundleId: appBundleId))
        updateFocusCache(world.existing)
        assertEquals(focus.workspace.name, "Q")
    }

    func testUnrelatedAppActivationCancelsLaunch() {
        _ = setUpWorld()
        beginWindowLaunch(appBundleId: appBundleId)
        let other = TestWindow.new(id: 3, parent: Workspace.get(byName: "W").rootTilingContainer, app: TestApp(pid: 2, appBundleId: "third-app"))
        updateFocusCache(other)
        assertEquals(focus.workspace.name, "W")
        assertNil(workspaceForWindowLaunch(windowId: 4, appBundleId: appBundleId))
    }

    func testFailedLaunchExpiresWithoutKeepingOldWindowBlocked() {
        let world = setUpWorld()
        let now = ContinuousClock.now
        beginWindowLaunch(appBundleId: appBundleId, now: now)
        updateFocusCache(world.existing, now: now.advanced(by: .seconds(4)))
        assertEquals(focus.workspace.name, "X")
        updateFocusCache(world.existing, now: now.advanced(by: .seconds(5)))
        assertEquals(focus.workspace.name, "Q")
        assertNil(workspaceForWindowLaunch(windowId: 3, appBundleId: appBundleId))
    }

    func testExpiredLaunchDoesNotPlaceALaterWindow() {
        _ = setUpWorld()
        let now = ContinuousClock.now
        beginWindowLaunch(appBundleId: appBundleId, now: now)
        assertNil(workspaceForWindowLaunch(windowId: 3, appBundleId: appBundleId, now: now.advanced(by: .seconds(5))))
    }

    func testLaunchFromEmptyWorkspace() {
        let world = setUpWorld()
        assertTrue(Workspace.get(byName: "empty").focusWorkspace())
        beginWindowLaunch(appBundleId: appBundleId)
        updateFocusCache(world.existing)
        assertEquals(focus.workspace.name, "empty")
        assertEquals(workspaceForWindowLaunch(windowId: 3, appBundleId: appBundleId)?.name, "empty")
    }

    func testWindowRulesStillOverrideLaunchWorkspace() async {
        let world = setUpWorld()
        beginWindowLaunch(appBundleId: appBundleId)
        let workspace = workspaceForWindowLaunch(windowId: 3, appBundleId: appBundleId).orDie()
        let created = TestWindow.new(id: 3, parent: workspace.rootTilingContainer)
        config.onWindowDetected = [WindowDetectedCallback(matcher: .command(.empty), rawRun: parseCommand("move-node-to-workspace W").cmdOrDie)]
        await runOnWindowDetected(ifConventional: created)
        finishWindowLaunch(created)
        updateFocusCache(created)
        assertEquals(created.nodeWorkspace?.name, "W")
        assertEquals(focus.windowOrNil?.windowId, world.source.windowId)
    }
}
