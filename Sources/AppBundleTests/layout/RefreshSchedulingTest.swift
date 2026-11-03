@testable import AppBundle
import Common
import XCTest

@MainActor
private final class Flag {
    var isSet = false
}

/// Heavy refreshes requested while a light session arranges windows are deferred until the last session ends,
/// and coalesced into one
@MainActor
final class RefreshSchedulingTest: XCTestCase {
    override func setUp() async throws { setUpWorkspacesForTests() }

    func testRefreshRequestedOutsideOfSessionsIsScheduledRightAway() {
        scheduleCancellableCompleteRefreshSession(.ax("created"))
        assertEquals(scheduledRefreshesForTests.map(\.event.description), ["ax(created)"])
    }

    func testRefreshesRequestedDuringSessionRunOnceAfterIt() async throws {
        try await runLightSession(.hotkeyBinding, .forceRun) {
            scheduleCancellableCompleteRefreshSession(.ax("created"))
            scheduleCancellableCompleteRefreshSession(.ax("destroyed"))
            assertTrue(scheduledRefreshesForTests.isEmpty)
        }
        assertEquals(scheduledRefreshesForTests.map(\.event.description), ["hotkeyBinding"])
        assertFalse(scheduledRefreshesForTests[0].optimisticallyPreLayoutWorkspaces)
    }

    func testOptimisticPreLayoutSurvivesCoalescing() async throws {
        try await runLightSession(.hotkeyBinding, .forceRun) {
            scheduleCancellableCompleteRefreshSession(.globalObserver("activated"), optimisticallyPreLayoutWorkspaces: true)
            scheduleCancellableCompleteRefreshSession(.ax("moved"))
        }
        assertEquals(scheduledRefreshesForTests.count, 1)
        assertTrue(scheduledRefreshesForTests[0].optimisticallyPreLayoutWorkspaces)
    }

    func testFocusFollowsMouseSessionReleasesDeferredRefreshWithoutAddingItsOwn() async throws {
        try await runLightSession(.focusFollowsMouse, .forceRun) {}
        assertTrue(scheduledRefreshesForTests.isEmpty)

        try await runLightSession(.focusFollowsMouse, .forceRun) {
            scheduleCancellableCompleteRefreshSession(.ax("created"))
        }
        assertEquals(scheduledRefreshesForTests.map(\.event.description), ["ax(created)"])
    }

    func testOverlappingSessionsScheduleOneRefreshAfterTheLastOneEnds() async throws {
        let gate = AwaitableOneTimeBroadcastLatch()
        let firstIsWaiting = Flag()
        async let first: () = runLightSession(.hotkeyBinding, .forceRun) {
            firstIsWaiting.isSet = true
            try await gate.await()
        }
        while !firstIsWaiting.isSet { await Task.yield() }

        try await runLightSession(.menuBarButton, .forceRun) {
            scheduleCancellableCompleteRefreshSession(.ax("created"))
        }
        XCTAssertTrue(scheduledRefreshesForTests.isEmpty, "The first session is still arranging windows")

        await gate.signalToAll()
        try await first
        assertEquals(scheduledRefreshesForTests.count, 1)
    }
}
