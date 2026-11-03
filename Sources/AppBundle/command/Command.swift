import AppKit
import Common

protocol Command: AeroAny, Equatable, Sendable {
    associatedtype T: CmdArgs

    var args: T { get }
    @MainActor
    func run(_ env: CmdEnv, _ io: CmdIo) async -> T.ExitCodeType

    /// We should reset closedWindowsCache when the command can potentially change the tree
    var shouldResetClosedWindowsCache: Bool { get }

    /// `false` only for commands that can't change anything besides the focus and which workspaces are visible.
    /// A direct workspace selection runs with an incremental ``WorkspaceSwitchScope``. The scope survives such
    /// commands (e.g. in on-focus-changed callbacks) and falls back to the full refresh after any other command.
    /// Defaults to `true`: a command must opt out explicitly
    var canMutateTreeBeyondFocus: Bool { get }
}

extension Command {
    var canMutateTreeBeyondFocus: Bool { true }
}

extension Command {
    static func == (lhs: Self, rhs: Self) -> Bool {
        return lhs.args.equals(rhs.args)
    }

    nonisolated func equals(_ other: any Command) -> Bool {
        (other as? Self).flatMap { self == $0 } ?? false
    }
}

extension Command {
    var info: CmdStaticInfo { T.info }
}

extension Command {
    @MainActor
    @discardableResult
    func run(_ env: CmdEnv, _ stdin: consuming CmdStdin) async -> CmdResult {
        return await Shell.cmd(self).run(env, stdin)
    }
}
