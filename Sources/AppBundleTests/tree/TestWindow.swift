@testable import AppBundle
import AppKit

/// What a real window would have sent to the Accessibility API
enum TestAxWrite: Equatable {
    case frame(topLeft: CGPoint?, size: CGSize?)
    case hideInCorner
    case unhideFromCorner
}

final class TestWindow: Window, CustomStringConvertible {
    private var _rect: Rect?
    var isMacosFullscreenForTest = false
    /// Every AX write the window would have made, in order
    var axWrites: [TestAxWrite] = []
    var isHiddenInCornerForTest = false

    @MainActor
    private init(_ id: UInt32, _ parent: NonLeafTreeNodeObject, _ adaptiveWeight: CGFloat, _ rect: Rect?, _ app: TestApp) {
        _rect = rect
        super.init(id: id, app, lastFloatingSize: nil, parent: parent, adaptiveWeight: adaptiveWeight, index: INDEX_BIND_LAST)
    }

    @discardableResult
    @MainActor
    static func new(id: UInt32, parent: NonLeafTreeNodeObject, adaptiveWeight: CGFloat = 1, rect: Rect? = nil, app: TestApp = .shared) -> TestWindow {
        let wi = TestWindow(id, parent, adaptiveWeight, rect, app)
        app._windows.append(wi)
        return wi
    }

    nonisolated var description: String { "TestWindow(\(windowId))" }

    @MainActor
    override func nativeFocus() {
        let app = app as! TestApp
        appForTests = app
        app.focusedWindow = self
    }

    override func closeAxWindow() {
        unbindFromParent()
    }

    override func getTitle(_ cm: CancellationMode) async throws -> String { description }

    @MainActor override func getAxRect(_ cm: CancellationMode) async throws -> Rect? { // todo change to not Optional
        _rect
    }

    @MainActor override func getAxSize(_ cm: CancellationMode) async throws -> CGSize? {
        _rect.map { CGSize(width: $0.width, height: $0.height) }
    }

    override func isMacosFullscreen(_ cm: CancellationMode) async throws -> Bool { isMacosFullscreenForTest }

    override func setAxFrame(_ topLeft: CGPoint?, _ size: CGSize?) {
        axWrites.append(.frame(topLeft: topLeft, size: size))
    }

    override var isHiddenInCorner: Bool { isHiddenInCornerForTest }

    @MainActor override func hideInCorner(_ corner: OptimalHideCorner) async throws {
        isHiddenInCornerForTest = true
        axWrites.append(.hideInCorner)
    }

    @MainActor override func unhideFromCorner() {
        guard isHiddenInCornerForTest else { return }
        isHiddenInCornerForTest = false
        axWrites.append(.unhideFromCorner)
    }
}
