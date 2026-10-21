import AppKit
import Common

/// The state that survives AeroSpace restarts and crashes:
/// - The window layout. Window IDs are only valid within one boot session
/// - The workspace-to-monitor assignment of every display setup and the profiles of the monitors. They survive reboots
struct PersistentState: Codable {
    var version: Int = 1
    var bootSessionUuid: String? = nil
    var world: FrozenWorld? = nil
    var focusedWorkspace: String? = nil
    var focusedWindowId: UInt32? = nil
    var displaySetups: [String: DisplaySetupMemory] = [:]
    /// Optional: state files written before the field was added don't have it
    var monitors: [MonitorUuid: MonitorProfile]? = nil
}

private let persistentStateUrl: URL = URL.applicationSupportDirectory
    .appending(path: "nospace")
    .appending(path: isDebug ? "state-debug.json" : "state.json")

/// The state that was read at startup. The world is restored once all the windows are detected
@MainActor private var stateAtStartup: PersistentState? = nil
@MainActor private var lastPersistedData: Data? = nil
@MainActor private var persistTask: Task<(), Never>? = nil

private var isPersistenceEnabled: Bool { !isUnitTest && !serverArgs.isReadOnly }

@MainActor
func loadPersistentState() {
    guard isPersistenceEnabled else { return }
    guard let data = try? Data(contentsOf: persistentStateUrl) else { return }
    switch Result(catching: { try JSONDecoder().decode(PersistentState.self, from: data) }) {
        case .success(let state):
            stateAtStartup = state
            lastPersistedData = data
            displaySetupMemories = state.displaySetups
            monitorProfiles = state.monitors ?? [:]
        case .failure(let error):
            eprint("Can't parse \(persistentStateUrl.path): \(error)")
    }
}

/// Restores the window layout from before the restart/crash. Must be called once all windows are detected
/// - Returns: true if anything was restored
@MainActor
func restorePersistedWorld() async throws -> Bool {
    guard let state = stateAtStartup else { return false }
    stateAtStartup = nil
    // Window IDs are reused across reboots
    guard let world = state.world, state.bootSessionUuid == bootSessionUuid else { return false }
    let aliveWorld = world.filterWindows { MacWindow.get(byId: $0.id) != nil }
    if aliveWorld.windowIds.isEmpty { return false }
    try await restore(aliveWorld)
    if let window = state.focusedWindowId.flatMap({ Window.get(byId: $0) }), aliveWorld.windowIds.contains(window.windowId) {
        _ = window.focusWindow()
    } else if let workspace = state.focusedWorkspace {
        _ = Workspace.get(byName: workspace).focusWorkspace()
    }
    return true
}

/// Writes the state to disk at most once per a couple of seconds
@MainActor
func schedulePersistState() {
    guard isPersistenceEnabled, persistTask == nil else { return }
    persistTask = Task.startUnstructured { @MainActor in
        try? await Task.sleep(for: .seconds(2))
        persistTask = nil
        persistStateNow()
    }
}

@MainActor
func persistStateNow() {
    guard isPersistenceEnabled, TrayMenuModel.shared.isEnabled else { return }
    let previous = lastPersistedData.flatMap { try? JSONDecoder().decode(PersistentState.self, from: $0) }
    var state = PersistentState(bootSessionUuid: bootSessionUuid, displaySetups: displaySetupMemories, monitors: monitorProfiles)
    let world = FrozenWorld.freeze()
    // When the screen is locked, all windows look closed. Don't overwrite the last good layout with an empty one
    let isScreenLocked = NSWorkspace.shared.frontmostApplication?.bundleIdentifier == lockScreenAppBundleId
    if isScreenLocked || world.windowIds.isEmpty, previous?.bootSessionUuid == bootSessionUuid {
        state.world = previous?.world
        state.focusedWorkspace = previous?.focusedWorkspace
        state.focusedWindowId = previous?.focusedWindowId
    } else {
        let focus = focus
        state.world = world
        state.focusedWorkspace = focus.workspace.name
        state.focusedWindowId = focus.windowOrNil?.windowId
    }

    let encoder = JSONEncoder()
    encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
    guard let data = try? encoder.encode(state), data != lastPersistedData else { return }
    do {
        try FileManager.default.createDirectory(at: persistentStateUrl.deletingLastPathComponent(), withIntermediateDirectories: true)
        try data.write(to: persistentStateUrl, options: .atomic)
        lastPersistedData = data
    } catch {
        eprint("Can't write \(persistentStateUrl.path): \(error)")
    }
}

private let bootSessionUuid: String? = {
    var size = 0
    guard unsafe sysctlbyname("kern.bootsessionuuid", nil, &size, nil, 0) == 0, size > 0 else { return nil }
    var buffer = [CChar](repeating: 0, count: size)
    guard unsafe sysctlbyname("kern.bootsessionuuid", &buffer, &size, nil, 0) == 0 else { return nil }
    return String(decoding: buffer.prefix { $0 != 0 }.map { UInt8(bitPattern: $0) }, as: UTF8.self)
}()
