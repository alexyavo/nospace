@testable import AppBundle
import Foundation
import XCTest

@MainActor
final class AwaitSignalOrTimeoutTest: XCTestCase {
    func testSignalBeforeTimeoutReturnsTrueRightAway() async {
        let start = ContinuousClock.now
        let drained = await awaitSignalOrTimeout(.seconds(5)) { signal in signal() }
        assertTrue(drained)
        assertTrue(ContinuousClock.now - start < .seconds(1))
    }

    func testSignalFromAnotherThreadReturnsTrue() async {
        let drained = await awaitSignalOrTimeout(.seconds(5)) { signal in
            Thread { signal() }.start()
        }
        assertTrue(drained)
    }

    func testMissingSignalReturnsFalseAfterTheTimeout() async {
        let start = ContinuousClock.now
        let drained = await awaitSignalOrTimeout(.milliseconds(50)) { _ in }
        assertFalse(drained)
        assertTrue(ContinuousClock.now - start >= .milliseconds(50))
    }

    func testLateAndRepeatedSignalsAreIgnored() async throws {
        var lateSignal: (@Sendable () -> ())? = nil
        let drained = await awaitSignalOrTimeout(.milliseconds(20)) { signal in lateSignal = signal }
        assertFalse(drained)
        lateSignal?()
        lateSignal?()
        try await Task.sleep(for: .milliseconds(30)) // A double resume would trap here
    }
}
