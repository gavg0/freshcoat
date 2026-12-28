import Foundation

enum Problem: UInt8 {
    case none, framework, scene, still, loop, context
}

/// What Freshcoat can read with `notify_get_state`.
struct LiveState: Equatable, CustomStringConvertible {
    static let layout: UInt64 = 1

    var revision: UInt16 = 0
    var surfaces = 0
    var playing = 0
    var problem = Problem.none

    var bits: UInt64 {
        UInt64(revision)
            | UInt64(min(surfaces, 255)) << 16
            | UInt64(min(playing, 255)) << 24
            | UInt64(problem.rawValue) << 32
            | Self.layout << 40
    }

    var description: String { "revision \(revision), \(surfaces) surfaces, \(playing) playing, problem \(problem)" }
}

final class StatePublisher {
    private var token: Int32 = NOTIFY_TOKEN_INVALID
    private let name: String

    init(name: String) {
        self.name = name
        let status = notify_register_check(name, &token)
        if status != NOTIFY_STATUS_OK { Log.line("state: notify_register_check failed, \(status)") }
    }

    func publish(_ state: LiveState) {
        let status = notify_set_state(token, state.bits)
        if status != NOTIFY_STATUS_OK { Log.line("state: notify_set_state failed, \(status)") }
        notify_post(name)
    }

    deinit { notify_cancel(token) }
}
