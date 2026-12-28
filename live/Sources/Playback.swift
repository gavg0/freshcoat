import Foundation

/// How the agent presents a surface.
enum Presentation: Equatable, CustomStringConvertible {
    case desktop, locked, idle, other(String)

    init(_ name: String) {
        switch name {
        case "default": self = .desktop
        case "locked": self = .locked
        case "idle": self = .idle
        default: self = .other(name)
        }
    }

    var description: String {
        switch self {
        case .desktop: "default"
        case .locked: "locked"
        case .idle: "idle"
        case let .other(name): name
        }
    }
}

enum Motion: Equatable {
    case play
    /// Ease out, then hold the frame.
    case runOut
    /// Nobody sees it: stand still at once.
    case stop
}

/// Decides for every surface whether it moves. No clock, no system calls: what happened goes in, `motion(of:)` comes out.
struct Playback: Equatable {
    struct Surface: Equatable {
        var display: UInt32
        var preview: Bool
        var presentation: Presentation
        var suspended: Bool
        /// It has only ever been a screen saver, so it is what is seen while the Mac is idle. A desktop that turns idle is covered by one.
        var saver: Bool
        /// Unlocked, but the agent hasn't said so yet.
        var stale = false
        /// The agent took it off the lock screen: loginwindow follows a moment later.
        var released = false
        var leaving = false
    }

    enum Event: Equatable {
        /// Presentation and activity are nil when the request doesn't carry them.
        case acquired(UUID, display: UInt32, preview: Bool, Presentation?, suspended: Bool?)
        /// Without an id it is meant for all.
        case updated(UUID?, Presentation?, suspended: Bool?)
        case moved(UUID, display: UInt32)
        case invalidated(UUID)
        case removed(UUID)
        case locked(Bool)
        /// Locked for long enough that the agent has said `locked` to every surface it is going to say it to.
        case lockSettled
        case displaysAsleep(Bool)
        case sessionAway(Bool)
        /// Low Power Mode, or the Mac is hot.
        case resting(Bool)

        /// Said by notifications and by the session's dictionary, which needn't agree at once.
        var isOfSession: Bool {
            switch self {
            case .locked, .sessionAway: true
            default: false
            }
        }
    }

    private(set) var surfaces: [UUID: Surface] = [:]
    private(set) var screenLocked = false
    private(set) var lockSettled = false
    private(set) var displaysAsleep = false
    private(set) var sessionAway = false
    private(set) var resting = false

    mutating func take(_ event: Event) {
        switch event {
        case let .acquired(id, display, preview, presentation, suspended):
            acquire(id, display: display, preview: preview, presentation, suspended: suspended)
        case let .updated(id, presentation, suspended):
            for id in id.map({ [$0] }) ?? Array(surfaces.keys) { update(id, presentation, suspended: suspended) }
        case let .moved(id, display):
            surfaces[id]?.display = display
        case let .invalidated(id):
            surfaces[id]?.leaving = true
        case let .removed(id):
            surfaces[id] = nil
        case let .locked(locked):
            guard screenLocked != locked else { return }
            screenLocked = locked
            lockSettled = false
            surfaces = surfaces.mapValues { surface in
                var surface = surface
                surface.stale = !locked && surface.presentation == .locked
                surface.released = false
                return surface
            }
        case .lockSettled:
            lockSettled = screenLocked
        case let .displaysAsleep(asleep):
            displaysAsleep = asleep
        case let .sessionAway(away):
            sessionAway = away
        case let .resting(rests):
            resting = rests
        }
    }

    func motion(of id: UUID) -> Motion {
        guard let surface = surfaces[id], !surface.leaving, !surface.suspended, !displaysAsleep, !sessionAway else { return .stop }
        return isSeenMoving(surface) && !resting ? .play : .runOut
    }

    private func isSeenMoving(_ surface: Surface) -> Bool {
        if surface.preview { return true }
        switch surface.presentation {
        case .locked: return !surface.stale
        case .idle: return surface.saver
        case .other: return false
        case .desktop:
            // The agent may leave a surface on `default` for the whole lock. It is the lock screen when no other one on its display is.
            return screenLocked && lockSettled && !surface.released
                && !surfaces.values.contains {
                    $0.display == surface.display && !$0.preview && !$0.leaving && $0.presentation != .desktop
                }
        }
    }

    private mutating func acquire(_ id: UUID, display: UInt32, preview: Bool, _ presentation: Presentation?, suspended: Bool?) {
        let sibling = surfaces.filter { $0.key != id && $0.value.display == display && $0.value.preview == preview && !$0.value.leaving }
            .max { $0.key.uuidString < $1.key.uuidString }?.value
        var surface =
            surfaces[id]
            ?? Surface(
                display: display, preview: preview, presentation: sibling?.presentation ?? .desktop, suspended: sibling?.suspended ?? false,
                saver: presentation == .idle
            )
        // Like an update that wakes it: the notification may be lost, and there may be no such update after this.
        if suspended == false, surfaces[id]?.suspended != false { displaysAsleep = false }
        surface.display = display
        surface.preview = preview
        surface.leaving = false
        surface.stale = false
        if let presentation { surface.presentation = presentation }
        surface.suspended = suspended ?? surface.suspended
        if surface.presentation == .desktop { surface.saver = false }
        surfaces[id] = surface
    }

    private mutating func update(_ id: UUID, _ presentation: Presentation?, suspended: Bool?) {
        guard var surface = surfaces[id] else { return }
        // The agent wakes its surfaces only when their display is on, whether or not the wake notification arrived.
        if surface.suspended, suspended == false { displaysAsleep = false }
        surface.suspended = suspended ?? surface.suspended
        if let presentation {
            surface.released = presentation == .desktop && (surface.released || surface.presentation != .desktop)
            surface.presentation = presentation
            surface.stale = false
            if presentation == .desktop { surface.saver = false }
        }
        surfaces[id] = surface
    }
}
