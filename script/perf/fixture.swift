import AppKit
let control = CommandLine.arguments[1]
let app = NSApplication.shared
app.setActivationPolicy(.regular)
var windows: [NSWindow] = []
var last = ""
let timer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { _ in
    guard let text = try? String(contentsOfFile: control, encoding: .utf8), text != last else { return }
    last = text
    if text.trimmingCharacters(in: .whitespacesAndNewlines) == "quit" { app.terminate(nil); return }
    if text.trimmingCharacters(in: .whitespacesAndNewlines) == "hide" { app.hide(nil); return }
    if text.trimmingCharacters(in: .whitespacesAndNewlines) == "show" { app.unhideWithoutActivation(); return }
    guard let count = Int(text.trimmingCharacters(in: .whitespacesAndNewlines)) else { return }
    while windows.count > count { windows.removeLast().close() }
    while windows.count < count {
        let window = NSWindow(contentRect: NSRect(x: 400, y: 400, width: 320, height: 240), styleMask: [.titled,.closable,.miniaturizable,.resizable], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.title = "NoSpace benchmark \(windows.count + 1)"
        window.minSize = NSSize(width: 40, height: 60)
        window.backgroundColor = .systemTeal
        window.orderFront(nil)
        windows.append(window)
    }
    print("windows", windows.map(\.windowNumber)); fflush(stdout)
}
app.run()
