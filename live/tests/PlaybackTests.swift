import CoreGraphics
import Foundation

/// What the agent and loginwindow really send, in the order they send it. The first ones are from the log of a Mac on 27.4.
enum PlaybackTests {
    private static let (a, b, c) = (UUID(), UUID(), UUID())

    private struct Story {
        var playback = Playback()
        mutating func then(_ event: Playback.Event) { playback.take(event) }
        mutating func acquire(
            _ id: UUID, on display: UInt32 = 1, _ presentation: Presentation? = .desktop, suspended: Bool? = false, preview: Bool = false
        ) {
            then(.acquired(id, display: display, preview: preview, presentation, suspended: suspended))
        }
        mutating func update(_ id: UUID?, _ presentation: Presentation?, suspended: Bool? = false) {
            then(.updated(id, presentation, suspended: suspended))
        }
        func shows(_ id: UUID, _ motion: Motion, _ when: String, line: Int = #line) {
            Check.same(playback.motion(of: id), motion, when, line: line)
        }
    }

    static func run() {
        Check.group("playback, locking by hand", lockByHand)
        Check.group("playback, closing the lid", lid)
        Check.group("playback, another screen saver", foreignSaver)
        Check.group("playback, as the screen saver", ownSaver)
        Check.group("playback, displays coming and going while locked", displays)
        Check.group("playback, Spaces and Mission Control", spaces)
        Check.group("playback, loginwindow first (26)", loginwindowFirst)
        Check.group("playback, unlock without a word from the agent", staleUnlock)
        Check.group("playback, another user", fastUserSwitching)
        Check.group("playback, heat and Low Power Mode", resting)
        Check.group("playback, previews", previews)
        Check.group("playback, leaving and coming back", leaving)
        Check.group("playback, messages for nobody and for all", addresses)
        Check.group("playback, requests that say half", halves)
        Check.group("playback, what the session says", session)
        Check.group("playback, whatever order", anyOrder)
    }

    private static func lockByHand() {
        var story = Story()
        story.acquire(a)
        story.shows(a, .runOut, "on the desktop")
        story.update(a, .locked)
        story.shows(a, .play, "the agent says locked before loginwindow does")
        story.then(.locked(true))
        story.then(.lockSettled)
        story.shows(a, .play, "locked")
        story.update(a, .desktop)
        story.shows(a, .runOut, "unlocking")
        story.then(.locked(false))
        story.shows(a, .runOut, "unlocked")
    }

    private static func lid() {
        var story = Story()
        story.acquire(a)
        story.then(.displaysAsleep(true))
        story.shows(a, .stop, "asleep")
        story.update(a, .desktop, suspended: true)
        story.update(a, .locked, suspended: true)
        story.then(.locked(true))
        story.then(.lockSettled)
        story.shows(a, .stop, "locked in its sleep")
        story.then(.displaysAsleep(false))
        story.shows(a, .stop, "awake, but not composited yet")
        story.update(a, .locked)
        story.shows(a, .play, "awake on the lock screen")
        story.update(a, .desktop)
        story.then(.locked(false))
        story.shows(a, .runOut, "unlocked")

        story.then(.displaysAsleep(true))
        story.update(a, .locked, suspended: true)
        story.update(a, .locked)
        story.shows(a, .play, "the wake notification got lost")

        for known in [true, false] {
            story = Story()
            story.acquire(a, .locked)
            story.then(.displaysAsleep(true))
            story.acquire(a, .locked)
            story.shows(a, .stop, "asked for again, but it never slept")
            if known { story.update(a, .locked, suspended: true) }
            story.acquire(known ? a : b, .locked)
            story.shows(a, .play, "the wake notification got lost, and it is acquired awake")
        }
    }

    private static func foreignSaver() {
        var story = Story()
        story.acquire(a)
        story.update(a, .idle)
        story.shows(a, .runOut, "covered by a screen saver")
        story.then(.locked(true))
        story.then(.lockSettled)
        story.shows(a, .runOut, "still covered, now locked")
        story.then(.displaysAsleep(true))
        story.update(a, .idle, suspended: true)
        story.then(.displaysAsleep(false))
        story.update(a, .idle)
        story.shows(a, .runOut, "the saver again for a moment")
        story.update(a, .locked)
        story.shows(a, .play, "then the lock screen")
        story.update(a, .desktop)
        story.shows(a, .runOut, "then the desktop")
    }

    private static func ownSaver() {
        var story = Story()
        story.acquire(a)
        story.update(a, .idle)
        story.acquire(b, .idle)
        story.shows(a, .runOut, "the desktop under it")
        story.shows(b, .play, "a surface of its own for the saver")
        story.then(.displaysAsleep(true))
        story.shows(b, .stop, "asleep")
        story.update(a, .idle, suspended: true)
        story.update(b, .idle, suspended: true)
        story.then(.invalidated(b))
        story.then(.removed(b))
        story.then(.displaysAsleep(false))
        story.update(a, .idle)
        story.update(a, .locked)
        story.shows(a, .play, "awake on the lock screen")

        story = Story()
        story.acquire(c, .idle)
        story.update(c, .desktop)
        story.update(c, .idle)
        story.shows(c, .runOut, "a display that came during a saver is a desktop like any other afterwards")
    }

    private static func displays() {
        var story = Story()
        story.acquire(a, on: 1)
        story.update(a, .locked)
        story.then(.locked(true))
        story.then(.lockSettled)
        story.acquire(b, on: 2, .locked)
        story.shows(b, .play, "plugged in while locked: only the request says so")
        for id in [a, b] { story.update(id, .locked, suspended: true) }
        story.shows(a, .stop, "both asleep, one")
        story.shows(b, .stop, "both asleep, two")
        for id in [a, b] { story.update(id, .locked) }
        story.shows(a, .play, "both awake, one")
        story.then(.invalidated(b))
        story.shows(b, .stop, "unplugged while locked")
        story.shows(a, .play, "the other goes on")
        story.then(.removed(b))
        story.then(.moved(a, display: 3))
        story.shows(a, .play, "it moved to another display")
        story.update(a, .desktop)
        story.shows(a, .runOut, "unlocked")

        story = Story()
        story.acquire(a, on: 1)
        story.update(a, .locked)
        story.acquire(b, on: 1, nil, suspended: nil)
        story.shows(b, .play, "a request that doesn't say (26) goes by the one before it")
        story.acquire(c, on: 2, nil, suspended: nil)
        story.shows(c, .runOut, "and stands still when there is none")
    }

    private static func spaces() {
        var story = Story()
        for id in [a, b, c] { story.acquire(id) }
        for id in [a, b, c] { story.shows(id, .runOut, "three Spaces, no lock") }
        story.update(b, .locked)
        story.then(.locked(true))
        story.then(.lockSettled)
        story.shows(b, .play, "the one that is up")
        story.shows(a, .runOut, "a Space nobody sees")
        story.shows(c, .runOut, "another one")
        story.update(b, .desktop)
        story.then(.locked(false))
        for id in [a, b, c] { story.update(id, .desktop) }
        for id in [a, b, c] { story.shows(id, .runOut, "Mission Control says default to all of them") }
    }

    /// Phosphene on 26: loginwindow first, and the agent may leave a surface on `default` for the whole lock.
    private static func loginwindowFirst() {
        var story = Story()
        story.acquire(a)
        story.acquire(b, on: 2)
        story.then(.locked(true))
        story.shows(a, .runOut, "nothing is said yet")
        story.update(a, .locked)
        story.shows(a, .play, "the agent follows")
        story.then(.lockSettled)
        story.shows(b, .play, "nobody said a word about the second display")
        story.then(.locked(false))
        story.shows(a, .runOut, "unlock ahead of the agent, one")
        story.shows(b, .runOut, "unlock ahead of the agent, two")
        story.update(a, .desktop)
        story.shows(a, .runOut, "and with it")
    }

    private static func staleUnlock() {
        var story = Story()
        story.acquire(a)
        story.update(a, .locked)
        story.then(.locked(true))
        story.then(.locked(false))
        story.shows(a, .runOut, "nothing may go on on the desktop")
        story.then(.locked(false))
        story.shows(a, .runOut, "said twice")
        story.update(a, .locked)
        story.then(.locked(true))
        story.shows(a, .play, "locked again")
        story.then(.locked(false))
        story.then(.locked(true))
        story.shows(a, .play, "unlocked and locked at once, no word in between")
    }

    private static func fastUserSwitching() {
        var story = Story()
        story.acquire(a)
        story.update(a, .locked)
        story.then(.locked(true))
        story.then(.sessionAway(true))
        story.shows(a, .stop, "somebody else is on the screen")
        story.update(a, .locked)
        story.shows(a, .stop, "whatever the agent says meanwhile")
        story.then(.sessionAway(false))
        story.shows(a, .play, "back on the lock screen")
        story.update(a, .desktop)
        story.then(.locked(false))
        story.shows(a, .runOut, "and in")
    }

    private static func resting() {
        var story = Story()
        story.acquire(a)
        story.update(a, .locked)
        story.then(.resting(true))
        story.shows(a, .runOut, "runs out softly, doesn't cut")
        story.then(.resting(false))
        story.shows(a, .play, "and goes on")
    }

    private static func previews() {
        var story = Story()
        story.acquire(a)
        story.acquire(b, preview: true)
        story.shows(b, .play, "moves in System Settings")
        story.shows(a, .runOut, "the desktop behind it doesn't")
        story.update(b, .desktop, suspended: true)
        story.shows(b, .stop, "scrolled away")
    }

    private static func leaving() {
        var story = Story()
        story.acquire(a)
        story.update(a, .locked)
        story.then(.invalidated(a))
        story.shows(a, .stop, "leaving")
        story.acquire(a, .locked)
        story.shows(a, .play, "back before it was gone")
        story.then(.invalidated(a))
        story.then(.removed(a))
        story.shows(a, .stop, "gone")
        story.update(a, .locked)
        story.shows(a, .stop, "an update doesn't bring it back")
    }

    private static func addresses() {
        var story = Story()
        story.acquire(a)
        story.acquire(b, on: 2)
        story.update(c, .locked)
        story.shows(a, .runOut, "meant for one that isn't ours")
        story.update(nil, .locked)
        story.shows(a, .play, "meant for all, one")
        story.shows(b, .play, "meant for all, two")
        story.update(a, .other("newer"))
        story.shows(a, .runOut, "a mode nobody knows stands still")
    }

    private static func halves() {
        var story = Story()
        story.acquire(a, .locked)
        story.update(a, nil, suspended: true)
        story.shows(a, .stop, "suspended, without a word about the mode")
        story.update(a, .locked, suspended: nil)
        story.shows(a, .stop, "a mode alone wakes nothing")
        story.then(.displaysAsleep(true))
        story.update(a, nil, suspended: false)
        story.shows(a, .play, "awake again, and still the lock screen")
        story.update(a, nil, suspended: nil)
        story.shows(a, .play, "nothing said, nothing changed")
        story.update(a, .desktop, suspended: nil)
        story.shows(a, .runOut, "only the mode")
        story.update(a, .locked)
        story.then(.locked(true))
        story.then(.locked(false))
        story.update(a, nil, suspended: false)
        story.shows(a, .runOut, "active alone doesn't bring an old lock screen back")
    }

    /// It says the same thing every time, so whatever got lost is put right by the next look.
    private static func session() {
        let (lock, console) = ("CGSSessionScreenIsLocked", kCGSessionOnConsoleKey as String)
        var levels = SessionLevels()
        let said = { (session: [String: Any]?) in levels.read(session).filter(\.isOfSession) }
        Check.same(said(nil), [], "no dictionary")
        Check.same(said([:]), [], "the sandbox may hide both")
        Check.same(said([console: true]), [.sessionAway(false)], "not locked, or hidden: nobody knows")
        Check.same(said([console: true, lock: true]), [.locked(true), .sessionAway(false)], "locked")
        Check.same(said([console: true, lock: true]), [.locked(true), .sessionAway(false)], "locked, said again")
        Check.same(said([console: false]), [.locked(false), .sessionAway(true)], "unlocked, somebody else is there")
        Check.same(said([console: true]), [.locked(false), .sessionAway(false)], "unlocked, said again")

        var story = Story()
        story.acquire(a)
        story.then(.locked(true))
        story.then(.lockSettled)
        story.then(.sessionAway(true))
        for event in said([console: true]) { story.then(event) }
        story.shows(a, .runOut, "neither unlocking nor coming back was announced")
    }

    /// Whatever happened before: on an unlocked desktop that the agent calls a desktop, nothing moves.
    private static func anyOrder() {
        var random = SystemRandomNumberGenerator()
        for _ in 0..<400 {
            var story = Story()
            for id in [a, b, c] { story.acquire(id, on: .random(in: 1...2, using: &random)) }
            for _ in 0..<30 {
                let id = [a, b, c].randomElement(using: &random)!
                let mode = [Presentation.desktop, .locked, .idle].randomElement(using: &random)!
                switch Int.random(in: 0..<9, using: &random) {
                case 0..<3: story.update(id, mode, suspended: .random(using: &random))
                case 3: story.then(.locked(.random(using: &random)))
                case 4: story.then(.lockSettled)
                case 5: story.then(.displaysAsleep(.random(using: &random)))
                case 6: story.then(.sessionAway(.random(using: &random)))
                case 7: story.then(.invalidated(id))
                default: story.acquire(id, on: .random(in: 1...2, using: &random), mode)
                }
            }
            story.then(.locked(false))
            for id in [a, b, c] {
                story.acquire(id)
                story.update(id, .desktop)
                Check.that(story.playback.motion(of: id) != .play, "moves on the desktop after \(story.playback)")
                story.then(.displaysAsleep(false))
                story.then(.sessionAway(false))
                story.update(id, .locked)
                story.shows(id, .play, "the next lock always moves")
                story.update(id, .desktop)
            }
        }
    }
}
