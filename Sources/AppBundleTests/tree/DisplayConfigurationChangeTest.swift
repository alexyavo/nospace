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

    func testWorkspaceWithoutPlacementGoesToTheBiggestMonitorOfTheSameOrientation() {
        let laptop = testMonitor("laptop", x: 0, width: 1496, height: 967, isMain: true)
        let smallVertical = testMonitor("small-vertical", x: 1496, width: 1080, height: 1920)
        let bigWide = testMonitor("big-wide", x: 2576, width: 3008, height: 1692)
        connect([laptop, smallVertical, bigWide])
        assertTrue(laptop.setActiveWorkspace(Workspace.get(byName: "L")))

        // "V" is created on another desk. The vertical monitor of that desk is on the left
        let otherVertical = testMonitor("other-vertical", x: -1440, width: 1440, height: 2560)
        connect([laptop, otherVertical])
        assertTrue(otherVertical.setActiveWorkspace(Workspace.get(byName: "V")))

        // The remembered desk doesn't place "V". It doesn't go to the closest monitor (the laptop)
        connect([laptop, smallVertical, bigWide])
        assertEquals(Workspace.get(byName: "V").workspaceMonitor.uuid, smallVertical.uuid)
    }

    func testWorkspaceWithoutPlacementGoesToTheBiggestMonitorIfNoneHasTheSameOrientation() {
        let laptop = testMonitor("laptop", x: 0, width: 1496, height: 967, isMain: true)
        let vertical = testMonitor("vertical", x: 1496, width: 1440, height: 2560)
        let wide = testMonitor("wide", x: 2936, width: 2560, height: 1440)
        connect([laptop, vertical, wide])
        assertTrue(laptop.setActiveWorkspace(Workspace.get(byName: "L")))
        assertTrue(vertical.setActiveWorkspace(Workspace.get(byName: "V")))
        assertTrue(wide.setActiveWorkspace(Workspace.get(byName: "W")))

        // A new desk: the new monitor pairs with the old wide monitor. The vertical monitor has no pair
        let newWide = testMonitor("new-wide", x: -1920, width: 1920, height: 1080)
        connect([laptop, newWide])

        assertEquals(Workspace.get(byName: "W").workspaceMonitor.uuid, newWide.uuid)
        assertEquals(Workspace.get(byName: "V").workspaceMonitor.uuid, newWide.uuid) // Rather than the closest laptop
    }

    func testMonitorsOfANewDeskConnectedOneByOneGetTheWorkspacesOfTheRememberedDesk() {
        // The office: vertical | wide | laptop
        let laptop = testMonitor("laptop", x: 3008, width: 1496, height: 967)
        let officeWide = testMonitor("office-wide", x: 0, width: 3008, height: 1692, isMain: true)
        let officeVertical = testMonitor("office-vertical", x: -1440, width: 1440, height: 2560)
        connect([officeVertical, officeWide, laptop])
        for (workspace, monitor) in [("C", laptop), ("D", officeWide), ("A", officeWide), ("Q", officeVertical)] {
            assertTrue(monitor.setActiveWorkspace(Workspace.get(byName: workspace)))
        }
        // A day on the laptop alone. Every workspace is visited, so all of them get assigned to the laptop
        let laptopAlone = testMonitor("laptop", x: 0, width: 1728, height: 1117, isMain: true)
        connect([laptopAlone])
        for workspace in ["A", "D", "Q", "C"] {
            assertTrue(laptopAlone.setActiveWorkspace(Workspace.get(byName: workspace)))
        }

        // Home, never seen before: laptop | wide | vertical. macOS connects the monitors one by one, so the display
        // setup "laptop + vertical" is active for a moment. It must not win over the office once the wide monitor is
        // connected: the wide monitor would be left without workspaces, and they would stay on the laptop
        let laptopAtHome = testMonitor("laptop", x: -1728, width: 1728, height: 1117)
        let homeWide = testMonitor("home-wide", x: 0, width: 3200, height: 1800, isMain: true)
        let homeVertical = testMonitor("home-vertical", x: 3200, width: 1440, height: 2560)
        connect([laptopAtHome, homeVertical])
        connect([laptopAtHome, homeVertical, homeWide])

        assertEquals(homeWide.activeWorkspace.name, "A")
        assertEquals(homeVertical.activeWorkspace.name, "Q")
        assertEquals(laptopAtHome.activeWorkspace.name, "C")
        assertEquals(Workspace.get(byName: "D").workspaceMonitor.uuid, homeWide.uuid)
    }

    func testLayoutIsTransposedOnMonitorOfTheOtherOrientation() {
        let wide = testMonitor("wide", x: 0, width: 2560, height: 1440, isMain: true)
        let tall = testMonitor("tall", x: 2560, width: 1440, height: 2560)
        connect([wide, tall])
        let workspace = Workspace.get(byName: "1")
        assertTrue(wide.setActiveWorkspace(workspace))
        workspace.fitLayoutOrientation(to: wide)
        workspace.rootTilingContainer.apply {
            TestWindow.new(id: 1, parent: $0, adaptiveWeight: 2)
            TilingContainer.newVTiles(parent: $0, adaptiveWeight: 1).apply {
                TestWindow.new(id: 2, parent: $0)
                TestWindow.new(id: 3, parent: $0)
            }
        }
        let original: LayoutDescription = .h_tiles([.window(1), .v_tiles([.window(2), .window(3)])])
        assertEquals(workspace.rootTilingContainer.layoutDescription, original)

        // Moved to the vertical monitor: the leftmost window becomes the topmost one, and it keeps its proportion
        assertTrue(tall.setActiveWorkspace(workspace))
        workspace.fitLayoutOrientation(to: tall)
        assertEquals(workspace.rootTilingContainer.layoutDescription, .v_tiles([.window(1), .h_tiles([.window(2), .window(3)])]))
        assertEquals(Window.get(byId: 1).orDie().getWeight(.v), 2)

        assertTrue(wide.setActiveWorkspace(workspace))
        workspace.fitLayoutOrientation(to: wide)
        assertEquals(workspace.rootTilingContainer.layoutDescription, original)
    }

    func testLayoutThatAlreadyFitsTheNewMonitorIsKept() {
        let wide = testMonitor("wide", x: 0, width: 2560, height: 1440, isMain: true)
        let tall = testMonitor("tall", x: 2560, width: 1440, height: 2560)
        connect([wide, tall])
        let workspace = Workspace.get(byName: "1")
        assertTrue(wide.setActiveWorkspace(workspace))
        workspace.fitLayoutOrientation(to: wide)
        // Stacked top to bottom on the wide monitor
        workspace.rootTilingContainer.changeOrientation(.v)
        workspace.rootTilingContainer.apply {
            TestWindow.new(id: 1, parent: $0)
            TestWindow.new(id: 2, parent: $0)
        }

        assertTrue(tall.setActiveWorkspace(workspace))
        workspace.fitLayoutOrientation(to: tall)
        assertEquals(workspace.rootTilingContainer.layoutDescription, .v_tiles([.window(1), .window(2)]))
    }

    func testLayoutIsKeptIfTheFeatureIsOff() {
        config.adaptLayoutToMonitorOrientation = false
        let wide = testMonitor("wide", x: 0, width: 2560, height: 1440, isMain: true)
        let tall = testMonitor("tall", x: 2560, width: 1440, height: 2560)
        connect([wide, tall])
        let workspace = Workspace.get(byName: "1")
        assertTrue(wide.setActiveWorkspace(workspace))
        workspace.fitLayoutOrientation(to: wide)
        workspace.rootTilingContainer.apply {
            TestWindow.new(id: 1, parent: $0)
            TestWindow.new(id: 2, parent: $0)
        }

        assertTrue(tall.setActiveWorkspace(workspace))
        workspace.fitLayoutOrientation(to: tall)
        assertEquals(workspace.rootTilingContainer.layoutDescription, .h_tiles([.window(1), .window(2)]))
    }

    func testLayoutIsKeptOnMonitorOfTheSameOrientation() {
        let wide16x10 = testMonitor("16:10", x: 0, width: 1728, height: 1080, isMain: true)
        let wide16x9 = testMonitor("16:9", x: 1728, width: 2560, height: 1440)
        connect([wide16x10, wide16x9])
        let workspace = Workspace.get(byName: "1")
        assertTrue(wide16x10.setActiveWorkspace(workspace))
        workspace.fitLayoutOrientation(to: wide16x10)
        workspace.rootTilingContainer.apply {
            TestWindow.new(id: 1, parent: $0)
            TestWindow.new(id: 2, parent: $0)
        }

        assertTrue(wide16x9.setActiveWorkspace(workspace))
        workspace.fitLayoutOrientation(to: wide16x9)
        assertEquals(workspace.rootTilingContainer.layoutDescription, .h_tiles([.window(1), .window(2)]))
    }

    func testWorkspaceCreatedOnVerticalMonitorIsNotTransposed() {
        config.defaultRootContainerOrientation = .auto
        let tall = testMonitor("tall", x: 0, width: 1440, height: 2560, isMain: true)
        connect([tall])
        let workspace = Workspace.get(byName: "new")
        assertTrue(tall.setActiveWorkspace(workspace))
        workspace.rootTilingContainer.apply {
            TestWindow.new(id: 1, parent: $0)
            TestWindow.new(id: 2, parent: $0)
        }

        workspace.fitLayoutOrientation(to: tall)
        assertEquals(workspace.rootTilingContainer.layoutDescription, .v_tiles([.window(1), .window(2)]))
    }
}

@MainActor
private func connect(_ monitors: [MonitorInfo]) {
    unsafe testMonitorInfos = monitors
    gcMonitors()
}
