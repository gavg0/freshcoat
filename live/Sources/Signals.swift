import AppKit
import CoreGraphics

/// What the Mac itself says about being locked, asleep, hot or short of power.
struct Signals {
    /// Starts reporting changes.
    var start: (@escaping (Playback.Event) -> Void) -> Void
    /// What can be read at any time, for whatever was missed while suspended.
    var levels: () -> [Playback.Event]

    static let real: Signals = {
        var session = SessionLevels()
        return Signals(start: observe, levels: { session.read(CGSessionCopyCurrentDictionary() as? [String: Any]) })
    }()

    private static func observe(_ report: @escaping (Playback.Event) -> Void) {
        let screens = NSWorkspace.shared.notificationCenter
        let session = DistributedNotificationCenter.default()
        let on = { (center: NotificationCenter, name: Notification.Name, event: Playback.Event) in
            _ = center.addObserver(forName: name, object: nil, queue: nil) { _ in report(event) }
        }
        on(screens, NSWorkspace.screensDidSleepNotification, .displaysAsleep(true))
        on(screens, NSWorkspace.screensDidWakeNotification, .displaysAsleep(false))
        on(screens, NSWorkspace.sessionDidResignActiveNotification, .sessionAway(true))
        on(screens, NSWorkspace.sessionDidBecomeActiveNotification, .sessionAway(false))
        on(session, Notification.Name("com.apple.screenIsLocked"), .locked(true))
        on(session, Notification.Name("com.apple.screenIsUnlocked"), .locked(false))
        for name in [ProcessInfo.thermalStateDidChangeNotification, Notification.Name.NSProcessInfoPowerStateDidChange] {
            _ = NotificationCenter.default.addObserver(forName: name, object: nil, queue: nil) { _ in report(.resting(rests)) }
        }
    }

    static var rests: Bool {
        let info = ProcessInfo.processInfo
        return info.isLowPowerModeEnabled || info.thermalState == .serious || info.thermalState == .critical
    }
}

/// The session's dictionary has a key for the lock only while it is locked, and the sandbox may hide it altogether.
/// So "unlocked" counts only once the key has been there. Everything is said every time, whatever the notifications said or didn't say.
struct SessionLevels {
    private var seesLock = false

    mutating func read(_ session: [String: Any]?) -> [Playback.Event] {
        var events: [Playback.Event] = [.resting(Signals.rests)]
        guard let session else { return events }
        let locked = session["CGSSessionScreenIsLocked"] as? Bool ?? false
        seesLock = seesLock || locked
        if seesLock { events.append(.locked(locked)) }
        if let console = session[kCGSessionOnConsoleKey] as? Bool { events.append(.sessionAway(!console)) }
        return events
    }
}
