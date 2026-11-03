import Common
import Foundation

/// Suspends until `signal` is called or `timeout` elapses, whichever comes first. Returns `true` if signaled in time.
/// `enqueue` arranges for `signal` to be called later, from any thread. Late and repeated signals are ignored.
/// Unlike a task group racing `Task.sleep`, the caller never waits for the slow side: a continuation that is
/// resumed by a stuck thread would otherwise keep the group alive until that thread gets to it
@MainActor
func awaitSignalOrTimeout(_ timeout: Duration, enqueue: (@escaping @Sendable () -> ()) -> ()) async -> Bool {
    let resumer = OneShotResumer()
    return await withCheckedContinuation { (cont: CheckedContinuation<Bool, Never>) in
        resumer.continuation = cont
        enqueue { Task.startUnstructured { @MainActor in resumer.resume(signaled: true) } }
        resumer.timer = Task.startUnstructured { @MainActor in
            try? await Task.sleep(for: timeout)
            resumer.resume(signaled: false)
        }
    }
}

@MainActor
private final class OneShotResumer {
    var continuation: CheckedContinuation<Bool, Never>? = nil
    var timer: Task<(), Never>? = nil

    func resume(signaled: Bool) {
        guard let continuation else { return }
        self.continuation = nil
        timer?.cancel()
        timer = nil
        continuation.resume(returning: signaled)
    }
}
