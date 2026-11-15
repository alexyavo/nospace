public struct ExecAndForgetCmdArgs: CmdArgs {
    /*conforms*/ public var commonState: CmdArgsCommonState
    public static let parser: CmdParser<Self> = .init(
        kind: .execAndForget,
        help: exec_and_forget_help_generated,
        flags: [:],
        posArgs: [],
    )

    public init(bashScript: String, newWindowAppBundleId: String? = nil) {
        self.commonState = .init([bashScript])
        self.bashScript = bashScript
        self.newWindowAppBundleId = newWindowAppBundleId
    }

    public let bashScript: String
    public let newWindowAppBundleId: String?

    public var commandSuffix: String {
        (newWindowAppBundleId.map { "--new-window \($0) " } ?? "") + bashScript
    }
}
