@testable import AppBundle
import Common
import XCTest

@MainActor
final class ExecCommandTest: XCTestCase {
    override func setUp() async throws { setUpWorkspacesForTests() }

    func testParseExecCommand() {
        testParseSingleCommandSucc("exec-and-forget echo 'foo'", ExecAndForgetCmdArgs(bashScript: " echo 'foo'"))
    }

    func testParseNewWindowLaunchPreservesShellScript() {
        let script = "open -na \"WezTerm\"; printf '%s' \"$HOME\""
        let args = ExecAndForgetCmdArgs(bashScript: script, newWindowAppBundleId: "com.github.wez.wezterm")
        testParseSingleCommandSucc("exec-and-forget --new-window com.github.wez.wezterm \(script)", args)
        testParseSingleCommandSucc(args.description, args)
    }

    func testNewWindowOptionRequiresAppAndScript() {
        for suffix in ["--new-window", "--new-window com.github.wez.wezterm", "--new-window --bad open", "--new-window 'WezTerm' open"] {
            testParseCommandFail("exec-and-forget \(suffix)", msg: "Expected --new-window <app-bundle-id> <bash-script>", exitCode: 2)
        }
    }

    func testShellNewWindowArgumentIsNotAnExecOption() {
        testParseSingleCommandSucc("exec-and-forget wezterm cli spawn --new-window", ExecAndForgetCmdArgs(bashScript: " wezterm cli spawn --new-window"))
    }
}
