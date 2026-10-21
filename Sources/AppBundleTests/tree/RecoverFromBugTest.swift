@testable import AppBundle
import Common
import XCTest

@MainActor
final class RecoverFromBugTest: XCTestCase {
    override func setUp() async throws {
        setUpWorkspacesForTests()
        unsafe allowRecoveryFromBugsInTests = true
    }

    func testDuplicateRootTilingContainersAreMerged() {
        let workspace = Workspace.get(byName: name)
        TilingContainer(parent: workspace, adaptiveWeight: 1, .h, .tiles, index: INDEX_BIND_LAST).apply {
            TestWindow.new(id: 1, parent: $0)
        }
        TilingContainer(parent: workspace, adaptiveWeight: 1, .v, .tiles, index: INDEX_BIND_LAST).apply {
            TestWindow.new(id: 2, parent: $0)
        }

        assertEquals(workspace.rootTilingContainer.layoutDescription, .h_tiles([.window(1), .window(2)]))
        assertEquals(workspace.children.filterIsInstance(of: TilingContainer.self).count, 1)
    }

    func testUnbindingUnboundNodeDoesntCrash() {
        let window = TestWindow.new(id: 1, parent: Workspace.get(byName: name).rootTilingContainer)
        window.unbindFromParent()

        let binding = window.unbindFromParent()
        assertTrue(binding.parent === NilTreeNode.instance)
        window.bind(to: binding.parent, adaptiveWeight: binding.adaptiveWeight, index: binding.index)
        assertNil(window.parent)
    }
}
