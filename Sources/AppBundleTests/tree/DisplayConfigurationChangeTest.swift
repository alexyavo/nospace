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

    func testWorkspaceToMonitorAssignmentIsRememberedPerDisplaySetup() {
        let laptop = testMonitor("laptop", x: 0, isMain: true)
        let external = testMonitor("external", x: 1920)

        // Docked: 1 and 3 are on the laptop, 2 and 4 are on the external monitor
        connect([laptop, external])
        for (workspace, monitor) in [("3", laptop), ("4", external), ("1", laptop), ("2", external)] {
            assertTrue(monitor.setActiveWorkspace(Workspace.get(byName: workspace)))
        }

        // Undocked: 4 is moved to the laptop
        connect([laptop])
        assertTrue(laptop.setActiveWorkspace(Workspace.get(byName: "4")))
        assertEquals(Workspace.get(byName: "4").workspaceMonitor.uuid, laptop.uuid)

        // Docked again: the docked layout is restored
        connect([laptop, external])
        assertEquals(laptop.activeWorkspace.name, "1")
        assertEquals(external.activeWorkspace.name, "2")
        assertEquals(Workspace.get(byName: "3").workspaceMonitor.uuid, laptop.uuid)
        assertEquals(Workspace.get(byName: "4").workspaceMonitor.uuid, external.uuid)

        // Undocked again: the undocked layout is restored
        connect([laptop])
        assertEquals(laptop.activeWorkspace.name, "4")
    }

    func testGarbageCollectedWorkspaceReturnsToRememberedMonitor() {
        let laptop = testMonitor("laptop", x: 0, isMain: true)
        let external = testMonitor("external", x: 1920)
        connect([laptop, external])
        assertTrue(external.setActiveWorkspace(Workspace.get(byName: "5")))
        assertTrue(external.setActiveWorkspace(Workspace.get(byName: "6")))

        Workspace.garbageCollectUnusedWorkspaces()
        assertNil(Workspace.all.first { $0.name == "5" })
        assertEquals(Workspace.get(byName: "5").workspaceMonitor.uuid, external.uuid)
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
        assertEquals(externalB.activeWorkspace.name, "2") // The new display setup adapts the layout of the most similar one
        assertTrue(externalB.setActiveWorkspace(Workspace.get(byName: "3")))

        connect([laptop, externalA])
        assertEquals(laptop.activeWorkspace.name, "1")
        assertEquals(externalA.activeWorkspace.name, "2")

        connect([laptop, externalB])
        assertEquals(laptop.activeWorkspace.name, "1")
        assertEquals(externalB.activeWorkspace.name, "3")
    }

    func testNewDeskAdaptsTheLayoutOfTheMostSimilarDisplaySetup() {
        // The old desk: laptop | regular | vertical
        let laptop = testMonitor("laptop", x: 0, width: 1496, height: 967, isMain: true)
        let oldRegular = testMonitor("old-regular", x: 1496, width: 2560, height: 1440)
        let oldVertical = testMonitor("old-vertical", x: 4056, width: 1440, height: 2560)
        connect([laptop, oldRegular, oldVertical])
        for (workspace, monitor) in [("C", laptop), ("1", laptop), ("D", oldRegular), ("A", oldRegular), ("Q", oldVertical)] {
            assertTrue(monitor.setActiveWorkspace(Workspace.get(byName: workspace)))
        }
        connect([laptop]) // Undocked

        // The new desk: vertical | regular | laptop. The external monitors have never been connected before
        let newVertical = testMonitor("new-vertical", x: -1440, width: 1440, height: 2560)
        let newRegular = testMonitor("new-regular", x: 0, width: 3008, height: 1692, isMain: true)
        let laptopOnTheRight = testMonitor("laptop", x: 3008, width: 1496, height: 967)
        connect([newVertical, newRegular, laptopOnTheRight])

        assertEquals(newVertical.activeWorkspace.name, "Q")
        assertEquals(newRegular.activeWorkspace.name, "A")
        assertEquals(laptopOnTheRight.activeWorkspace.name, "1")
        assertEquals(Workspace.get(byName: "D").workspaceMonitor.uuid, newRegular.uuid)
        assertEquals(Workspace.get(byName: "C").workspaceMonitor.uuid, laptop.uuid)
    }

    func testAlikeMonitorsArePairedByPosition() {
        let laptop = testMonitor("laptop", x: 0, isMain: true)
        connect([laptop, testMonitor("home-left", x: 1920), testMonitor("home-right", x: 3840)])
        assertTrue(testMonitor("home-left", x: 1920).setActiveWorkspace(Workspace.get(byName: "L")))
        assertTrue(testMonitor("home-right", x: 3840).setActiveWorkspace(Workspace.get(byName: "R")))

        let officeLeft = testMonitor("office-left", x: 1920)
        let officeRight = testMonitor("office-right", x: 3840)
        connect([laptop, officeRight, officeLeft])
        assertEquals(officeLeft.activeWorkspace.name, "L")
        assertEquals(officeRight.activeWorkspace.name, "R")
    }

    func testMostRecentOfEquallySimilarDisplaySetupsIsAdapted() {
        let laptop = testMonitor("laptop", x: 0, isMain: true)
        let home = testMonitor("home", x: 1920)
        let office = testMonitor("office", x: 1920)
        connect([laptop, home])
        assertTrue(home.setActiveWorkspace(Workspace.get(byName: "H")))
        connect([laptop, office])
        assertTrue(office.setActiveWorkspace(Workspace.get(byName: "O")))

        let hotel = testMonitor("hotel", x: 1920)
        connect([laptop, hotel])
        assertEquals(hotel.activeWorkspace.name, "O")
    }
}

@MainActor
private func connect(_ monitors: [MonitorInfo]) {
    unsafe testMonitorInfos = monitors
    gcMonitors()
}
