import AppKit
import Common
import os

private let logger = Logger(subsystem: aeroSpaceAppId, category: "recovered-bug")
private let logFileUrl: URL = FileManager.default.homeDirectoryForCurrentUser
    .appending(path: "Library/Logs/nospace/recovered-bugs.log")
private let maxLogFileSize = 5 * 1024 * 1024

/// Unit tests that exercise recovery paths set it to true. Otherwise, unit tests fail fast on bugs like `die` does
nonisolated(unsafe) var allowRecoveryFromBugsInTests = false

/// Use it instead of `die` in places where the state can be repaired.
/// `die` terminates AeroSpace and throws the window layout away. Instead, log the bug and let the caller rebuild the state
///
/// The log: `log stream --predicate 'category == "recovered-bug"'` and ~/Library/Logs/nospace/recovered-bugs.log
func recoverFromBug(
    _ message: String,
    file: StaticString = #fileID,
    line: Int = #line,
    column: Int = #column,
    function: String = #function,
) {
    if isUnitTest && !(unsafe allowRecoveryFromBugsInTests) {
        die(message, file: file, line: line, column: column, function: function)
    }
    let location = "\(file):\(line):\(column) \(function)"
    logger.fault("\(location, privacy: .public): \(message, privacy: .public)")
    if !isUnitTest {
        appendToLogFile("[\(Date.now.ISO8601Format())] \(location): \(message)\n\(getStringStacktrace())\n\n")
    }
}

/// Same as `check`, but the caller recovers if the condition doesn't hold. See: ``recoverFromBug(_:file:line:column:function:)``
@discardableResult
func checkOrRecover(
    _ condition: Bool,
    _ message: @autoclosure () -> String = "",
    file: StaticString = #fileID,
    line: Int = #line,
    column: Int = #column,
    function: String = #function,
) -> Bool {
    if !condition {
        recoverFromBug(message(), file: file, line: line, column: column, function: function)
    }
    return condition
}

private func appendToLogFile(_ text: String) {
    let fileManager = FileManager.default
    try? fileManager.createDirectory(at: logFileUrl.deletingLastPathComponent(), withIntermediateDirectories: true)
    if let size = try? fileManager.attributesOfItem(atPath: logFileUrl.path)[.size] as? Int, size > maxLogFileSize {
        let rotated = logFileUrl.appendingPathExtension("1")
        try? fileManager.removeItem(at: rotated)
        try? fileManager.moveItem(at: logFileUrl, to: rotated)
    }
    if !fileManager.fileExists(atPath: logFileUrl.path) {
        fileManager.createFile(atPath: logFileUrl.path, contents: nil)
    }
    guard let handle = try? FileHandle(forWritingTo: logFileUrl) else { return }
    defer { try? handle.close() }
    _ = try? handle.seekToEnd()
    try? handle.write(contentsOf: Data(text.utf8))
}
