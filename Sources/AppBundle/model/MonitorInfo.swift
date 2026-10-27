import AppKit
import Common
import os

/// Stable hardware identity of a display. Unlike the monitor position, it doesn't change when displays are
/// connected, disconnected or rearranged, and it survives reboots
///
/// It's the display UUID that macOS itself uses to remember display arrangements (CGDisplayCreateUUIDFromDisplayID)
struct MonitorUuid: Hashable, Sendable, Codable, CodingKeyRepresentable, Comparable, CustomStringConvertible {
    let raw: String

    init(_ raw: String) { self.raw = raw }

    var codingKey: any CodingKey { DictionaryKey(stringValue: raw) }
    init?<T: CodingKey>(codingKey: T) { raw = codingKey.stringValue }

    init(from decoder: any Decoder) throws { raw = try decoder.singleValueContainer().decode(String.self) }
    func encode(to encoder: any Encoder) throws {
        var container = encoder.singleValueContainer()
        try container.encode(raw)
    }

    static func < (lhs: MonitorUuid, rhs: MonitorUuid) -> Bool { lhs.raw < rhs.raw }
    var description: String { raw }

    private struct DictionaryKey: CodingKey {
        let stringValue: String
        init(stringValue: String) { self.stringValue = stringValue }
        var intValue: Int? { nil }
        init?(intValue: Int) { nil }
    }
}

/// What a monitor looks like, as it was the last time it was connected. It's persisted
struct MonitorProfile: Equatable, Sendable, Codable {
    let name: String
    let topLeftX: CGFloat
    let topLeftY: CGFloat
    let width: CGFloat
    let height: CGFloat

    init(_ monitor: MonitorInfo) {
        name = monitor.name
        topLeftX = monitor.rect.topLeftX
        topLeftY = monitor.rect.topLeftY
        width = monitor.rect.width
        height = monitor.rect.height
    }

    var rect: Rect { Rect(topLeftX: topLeftX, topLeftY: topLeftY, width: width, height: height) }
    var isPortrait: Bool { width < height }
    var orientation: Orientation { isPortrait ? .v : .h }
}

struct MonitorInfoImpl {
    let monitorAppKitNsScreenScreensId: Int
    let uuid: MonitorUuid
    let name: String
    let rect: Rect
    let visibleRect: Rect
    let isMain: Bool
}

extension MonitorInfoImpl: MonitorInfo {
    var height: CGFloat { rect.height }
    var width: CGFloat { rect.width }
}

/// Use it instead of NSScreen because it can be mocked in tests
protocol MonitorInfo: AeroAny {
    /// The index in NSScreen.screens array. 1-based index
    var monitorAppKitNsScreenScreensId: Int { get }
    /// Use it to identify monitors. Don't use ``rect`` for that, monitors move when the display configuration changes
    var uuid: MonitorUuid { get }
    var name: String { get }
    var rect: Rect { get }
    var visibleRect: Rect { get }
    var width: CGFloat { get }
    var height: CGFloat { get }
    var isMain: Bool { get }
}

extension MonitorInfo {
    /// `.h` for wide monitors, `.v` for tall (portrait) ones. The exact aspect ratio doesn't matter
    var orientation: Orientation { width >= height ? .h : .v }
}

final class LazyMonitorInfo: MonitorInfo {
    private let screen: NSScreen
    let monitorAppKitNsScreenScreensId: Int
    let name: String
    let width: CGFloat
    let height: CGFloat
    let isMain: Bool
    private var _rect: Rect?
    private var _visibleRect: Rect?

    init(monitorAppKitNsScreenScreensId: Int, isMain: Bool, _ screen: NSScreen) {
        self.monitorAppKitNsScreenScreensId = monitorAppKitNsScreenScreensId
        self.name = screen.localizedName
        self.width = screen.frame.width // Don't call rect because it would cause recursion during mainMonitor init
        self.height = screen.frame.height // Don't call rect because it would cause recursion during mainMonitor init
        self.screen = screen
        self.isMain = isMain
    }

    var rect: Rect {
        _rect ?? screen.rect.also { _rect = $0 }
    }

    var visibleRect: Rect {
        _visibleRect ?? screen.visibleRect.also { _visibleRect = $0 }
    }

    var uuid: MonitorUuid { screen.uuid }
}

/// CGDisplayCreateUUIDFromDisplayID is two orders of magnitude slower than NSScreen.screens, and monitorInfos is hot.
///
/// Display IDs are not stable: when displays are reconnected, a display can get the ID that another display had before
/// (two external monitors were observed to swap their IDs). A stale entry would give a monitor the identity, and with
/// it the workspaces, of another monitor. The cache is dropped on every display configuration change, and an entry is
/// trusted only for the display name it was computed for
private let displayUuidCache = OSAllocatedUnfairLock<[CGDirectDisplayID: (name: String, uuid: MonitorUuid)]>(initialState: [:])

/// Must be called when the display configuration changes
func invalidateDisplayUuidCache() {
    displayUuidCache.withLock { $0 = [:] }
}

func displayUuid(displayId: CGDirectDisplayID, name: String, compute: () -> MonitorUuid) -> MonitorUuid {
    if let cached = displayUuidCache.withLock({ $0[displayId] }), cached.name == name { return cached.uuid }
    let uuid = compute()
    displayUuidCache.withLock { $0[displayId] = (name, uuid) }
    return uuid
}

// Note to myself: Don't use NSScreen.main, it's garbage
// 1. The name is misleading, it's supposed to be called "focusedScreen"
// 2. It's inaccurate because NSScreen.main doesn't work correctly from NSWorkspace.didActivateApplicationNotification &
//    kAXFocusedWindowChangedNotification callbacks.
extension NSScreen {
    fileprivate func toMonitorInfo(monitorAppKitNsScreenScreensId: Int, uuid: MonitorUuid) -> MonitorInfo {
        MonitorInfoImpl(
            monitorAppKitNsScreenScreensId: monitorAppKitNsScreenScreensId,
            uuid: uuid,
            name: localizedName,
            rect: rect,
            visibleRect: visibleRect,
            isMain: isMainScreen,
        )
    }

    fileprivate var isMainScreen: Bool {
        frame.minX == 0 && frame.minY == 0
    }

    fileprivate var displayId: CGDirectDisplayID? {
        (deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber)?.uint32Value
    }

    fileprivate var uuid: MonitorUuid {
        guard let displayId else { return MonitorUuid("name:\(localizedName)") }
        return displayUuid(displayId: displayId, name: localizedName) { Self.computeUuid(displayId) }
    }

    private static func computeUuid(_ displayId: CGDirectDisplayID) -> MonitorUuid {
        if let cfUuid = unsafe CGDisplayCreateUUIDFromDisplayID(displayId)?.takeRetainedValue(),
           let string = CFUUIDCreateString(nil, cfUuid) as String?
        {
            return MonitorUuid(string)
        }
        return MonitorUuid("display:\(displayId)")
    }

    /// The property is a replacement for Apple's crazy ``frame``
    ///
    /// - For ``MacWindow.topLeftCorner``, (0, 0) is main screen top left corner, and positive y-axis goes down.
    /// - For ``frame``, (0, 0) is main screen bottom left corner, and positive y-axis goes up (which is crazy).
    ///
    /// The property "normalizes" ``frame``
    fileprivate var rect: Rect { frame.monitorFrameNormalized() }

    /// Same as ``rect`` but for ``visibleFrame``
    fileprivate var visibleRect: Rect { visibleFrame.monitorFrameNormalized() }
}

private let testMonitorInfoRect = Rect(topLeftX: 0, topLeftY: 0, width: 1920, height: 1080)
private let testMonitorInfo = MonitorInfoImpl(
    monitorAppKitNsScreenScreensId: 1,
    uuid: MonitorUuid("test-monitor"),
    name: "Test Monitor",
    rect: testMonitorInfoRect,
    visibleRect: testMonitorInfoRect,
    isMain: true,
)

/// Unit tests can simulate display configuration changes with it. nil means the single default test monitor
nonisolated(unsafe) var testMonitorInfos: [MonitorInfo]? = nil

var mainMonitorInfo: MonitorInfo {
    if isUnitTest {
        let monitors = unsafe testMonitorInfos ?? [testMonitorInfo]
        return monitors.first(where: \.isMain) ?? monitors.first ?? testMonitorInfo
    }
    let screens = NSScreen.screens
    // Fallback: If main screen can't be found (e.g., during display reconfiguration),
    // return screens.first or testMonitor to avoid crash
    let screen = screens.withIndex.singleOrNil(where: \.value.isMainScreen) ?? screens.first.map { (0, $0) }
    guard let screen else { return testMonitorInfo }
    return LazyMonitorInfo(monitorAppKitNsScreenScreensId: screen.index + 1, isMain: true, screen.value)
}

var monitorInfos: [MonitorInfo] {
    if isUnitTest { return unsafe testMonitorInfos ?? [testMonitorInfo] }
    let screens = NSScreen.screens
    var uuids = screens.map(\.uuid)
    // Identical displays without serial numbers might share the UUID. Keep the identities unique and deterministic
    var seen: [MonitorUuid: Int] = [:]
    for index in screens.indices.sorted(by: { (screens[$0].displayId ?? 0) < (screens[$1].displayId ?? 0) }) {
        let uuid = uuids[index]
        let count = seen[uuid, default: 0] + 1
        seen[uuid] = count
        if count > 1 { uuids[index] = MonitorUuid("\(uuid.raw)#\(count)") }
    }
    return screens.enumerated().map {
        $0.element.toMonitorInfo(monitorAppKitNsScreenScreensId: $0.offset + 1, uuid: uuids[$0.offset])
    }
}

var sortedMonitorInfos: [MonitorInfo] {
    monitorInfos.sortedBy([\.rect.minX, \.rect.minY])
}
