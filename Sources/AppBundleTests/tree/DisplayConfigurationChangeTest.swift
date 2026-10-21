@testable import AppBundle
import Common
import XCTest

@MainActor
final class DisplayConfigurationChangeTest: XCTestCase {
    override func setUp() async throws { setUpWorkspacesForTests() }

    func testStaleMonitorSnapshotDoesntRecurseInfinitely() {
        let laptop = testMonitor("laptop", x: 0, isMain: true)
        let external = testMonitor("external", x: 1920)
        connect([laptop, external])
        assertTrue(laptop.setActiveWorkspace(Workspace.get(byName: "1")))

        connect([laptop]) // Disconnect the external monitor while `external` snapshot is still in use
        assertEquals(external.activeWorkspace.name, "1") // https://github.com/nikitabobko/AeroSpace/issues/506
    }

    func testMonitorsAreIdentifiedByUuidRatherThanByPosition() {
        connect([testMonitor("laptop", x: 0, isMain: true), testMonitor("external", x: 1920)])
        assertTrue(testMonitor("laptop", x: 0).setActiveWorkspace(Workspace.get(byName: "1")))
        assertTrue(testMonitor("external", x: 1920).setActiveWorkspace(Workspace.get(byName: "2")))

        // The external monitor becomes the main monitor. The positions of all monitors change
        let laptop = testMonitor("laptop", x: -1920)
        let external = testMonitor("external", x: 0, isMain: true)
        connect([laptop, external])

        assertEquals(laptop.activeWorkspace.name, "1")
        assertEquals(external.activeWorkspace.name, "2")
        assertEquals(Workspace.get(byName: "2").workspaceMonitor.uuid, external.uuid)
    }

    func testVisibleWorkspaceReturnsToReconnectedMonitor() {
        let laptop = testMonitor("laptop", x: 0, isMain: true)
        let external = testMonitor("external", x: 1920)
        connect([laptop, external])
        assertTrue(laptop.setActiveWorkspace(Workspace.get(byName: "1")))
        assertTrue(external.setActiveWorkspace(Workspace.get(byName: "2")))

        connect([laptop])
        assertEquals(laptop.activeWorkspace.name, "1")
        assertFalse(Workspace.get(byName: "2").isVisible)
        assertEquals(Workspace.get(byName: "2").workspaceMonitor.uuid, laptop.uuid) // The closest connected monitor

        connect([laptop, external])
        assertEquals(laptop.activeWorkspace.name, "1")
        assertEquals(external.activeWorkspace.name, "2")
    }

    func testDifferentMonitorAtTheSamePosition() {
        let laptop = testMonitor("laptop", x: 0, isMain: true)
        let externalA = testMonitor("external-a", x: 1920)
        let externalB = testMonitor("external-b", x: 1920)
        connect([laptop, externalA])
        assertTrue(laptop.setActiveWorkspace(Workspace.get(byName: "1")))
        assertTrue(externalA.setActiveWorkspace(Workspace.get(byName: "2")))

        // Same number of monitors at the same positions, but a different external monitor
        connect([laptop, externalB])
        assertEquals(externalB.activeWorkspace.name, "2") // Workspaces of disconnected monitors go to the closest monitor
        assertTrue(externalB.setActiveWorkspace(Workspace.get(byName: "3")))

        connect([laptop, externalA])
        assertEquals(laptop.activeWorkspace.name, "1")
        assertEquals(externalA.activeWorkspace.name, "2")

        connect([laptop, externalB])
        assertEquals(laptop.activeWorkspace.name, "1")
        assertEquals(externalB.activeWorkspace.name, "3")
    }
}

@MainActor
private func connect(_ monitors: [MonitorInfo]) {
    unsafe testMonitorInfos = monitors
    gcMonitors()
}
