@testable import AppBundle
import Common
import XCTest

final class DisplayUuidCacheTest: XCTestCase {
    override func setUp() { invalidateDisplayUuidCache() }

    func testUuidIsCachedPerDisplayId() {
        var computations = 0
        func compute() -> MonitorUuid {
            computations += 1
            return MonitorUuid("vertical")
        }
        assertEquals(displayUuid(displayId: 2, name: "DELL U2515H", compute: compute), MonitorUuid("vertical"))
        assertEquals(displayUuid(displayId: 2, name: "DELL U2515H", compute: compute), MonitorUuid("vertical"))
        assertEquals(computations, 1)
    }

    func testDisplayIdReusedByAnotherDisplayIsNotServedFromTheCache() {
        // After the two external monitors were reconnected, they swapped their display IDs
        assertEquals(displayUuid(displayId: 2, name: "DELL U2515H") { MonitorUuid("vertical") }, MonitorUuid("vertical"))
        assertEquals(displayUuid(displayId: 2, name: "DELL U2723QE") { MonitorUuid("wide") }, MonitorUuid("wide"))
        assertEquals(displayUuid(displayId: 2, name: "DELL U2723QE") { MonitorUuid("unexpected") }, MonitorUuid("wide"))
    }

    func testCacheIsDroppedWhenTheDisplayConfigurationChanges() {
        assertEquals(displayUuid(displayId: 2, name: "DELL U2515H") { MonitorUuid("old") }, MonitorUuid("old"))
        invalidateDisplayUuidCache()
        assertEquals(displayUuid(displayId: 2, name: "DELL U2515H") { MonitorUuid("new") }, MonitorUuid("new"))
    }
}
