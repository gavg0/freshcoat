import AppKit
import AVFoundation

/// The whole way: an agent asks over XPC, a window hosts the context, and WindowServer's pixels are what counts.
enum PictureTests {
    private static let size = CGSize(width: 1200, height: 750)
    static var revision: UInt16 = 0
    static var report: ((Playback.Event) -> Void)?
    private static let stateName = "dev.gavg.freshcoat.live.tests.state.\(getpid())"
    /// What the session says when it is read next. Only on the engine's queue.
    private static var levels: [Playback.Event] = []
    /// What it says every time.
    static var always: [Playback.Event] = []
    static let engine = Engine(
        signals: Signals(start: { report = $0 }, levels: { defer { levels = [] }; return levels + always }), stateName: stateName)
    static var agent: Agent!
    static var (stillA, loopA, stillB, loopB) = ("", "", "", "")

    static func run() {
        Check.group("picture, test videos") {
            let folder = Videos.folder
            (stillA, loopA) = (
                try Videos.still("a", in: folder, seed: 0, size: size), try Videos.loop("a", in: folder, seed: 0, size: size, frames: 60)
            )
            (stillB, loopB) = (
                try Videos.still("b", in: folder, seed: 1, size: size), try Videos.loop("b", in: folder, seed: 1, size: size, frames: 90)
            )
            try write(other: (stillA, loopA))
            Pace.shared = Pace(loopB)
            agent = Agent(engine: engine)
            SettingsPush.start(engine: engine)
            engine.start(missing: Wire.missing)
            engine.queue.sync {}
            Check.same(state().revision, 0, "acknowledged without a surface")
        }
        guard Check.failed.isEmpty || agent != nil else { return }
        Check.group("picture, lock and unlock", lockAndUnlock)
        Check.group("picture, new scenes", newScenes)
        Check.group("picture, a lock nobody announces", quietLock)
        Check.group("picture, a session that lags behind", laggingSession)
        Check.group("picture, a slot that is used again", reuse)
        Check.group("picture, time ahead of reading", ahead)
        Check.group("picture, a loop nobody has seen yet", unseen)
        Check.group("picture, a loop that breaks on its way out", breaksLeaving)
        Check.group("picture, growing while the still is read", growing)
        Check.group("picture, a loop that comes back during a fade", duringFade)
        Check.group("picture, suspended and asleep", suspended)
        Check.group("picture, several surfaces", severalSurfaces)
        Check.group("picture, files that go or are broken", files)
        Check.group("picture, a part of a video", crop)
        print("     \(throttled) times macOS showed hidden windows at a frame a second or so, and how smooth it is couldn't be told")
        Check.group("picture, small talk") {
            Check.same(agent.smallTalk(), [], "unanswered")
            SettingsPush.queue.suspend()
            let asked = Date()
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { SettingsPush.queue.resume() }
            Check.that(agent.settings() != nil, "no settings page")
            Check.that(-asked.timeIntervalSinceNow > 0.35, "the settings page is made where the frames are handed over")
            wait(4) { !agent.pages.isEmpty }
            Check.that(!agent.pages.isEmpty, "the agent isn't told about the picture")
            Check.same(agent.errors, [], "the connection")
        }
    }

    // MARK: Scenes and state

    static func write(
        displays: [String: (String, String?)] = [:], other: (String, String?), crop: [Double]? = nil, tell: Bool = true
    ) throws {
        revision &+= 1
        let entry = { (picture: (String, String?)) -> [String: Any] in
            var entry: [String: Any] = ["still": picture.0, "loop": picture.1 ?? NSNull()]
            if let crop { entry["crop"] = crop }
            return entry
        }
        let scene: [String: Any] = ["version": 1, "revision": Int(revision), "displays": displays.mapValues(entry), "other": entry(other)]
        try JSONSerialization.data(withJSONObject: scene).write(to: URL(fileURLWithPath: Places.scene), options: .atomic)
        if tell { notify_post(Names.sceneChanged) }
    }

    static func state() -> (revision: Int, surfaces: Int, playing: Int, problem: Int) {
        var token: Int32 = 0
        var bits: UInt64 = 0
        notify_register_check(stateName, &token)
        notify_get_state(token, &bits)
        notify_cancel(token)
        return (Int(bits & 0xFFFF), Int(bits >> 16 & 0xFF), Int(bits >> 24 & 0xFF), Int(bits >> 32 & 0xFF))
    }

    // MARK: What one sees

    private static var worst = (mean: 0.0, most: 0)

    static func shot(_ host: Host, _ when: String, line: Int = #line) -> Shot? {
        guard let shot = host.shot() else { Check.fail("\(when): no picture of the window (line \(line))"); return nil }
        if let hole = shot.hole {
            shot.save("hole")
            Check.fail("\(when): \(hole) (line \(line))")
        }
        return shot
    }

    /// The pictures of the window while something happens: none has a hole, and the bar only goes forward, never further than time has.
    static func watch(_ host: Host, _ length: TimeInterval, _ when: String, loop: Double, ground: Shot? = nil, line: Int = #line)
        -> [Double]
    {
        let film = host.film(length)
        Check.that(film.count > Int(length * 8), "\(when): only \(film.count) pictures", line: line)
        var way: [Double] = []
        var last: (time: TimeInterval, share: Double)?
        var stood = 0.0
        for (time, shot) in film {
            if let hole = shot.hole { shot.save("hole"); Check.fail("\(when): \(hole) after \(time.short)s (line \(line))") }
            if let ground {
                let difference = shot.difference(ground, whole: false)
                worst = (max(worst.mean, difference.mean), max(worst.most, difference.most))
                Check.that(difference.mean < 2, "\(when): the colours are off by \(difference) after \(time.short)s", line: line)
            }
            guard let share = shot.share else { continue }
            way.append(share)
            guard let before = last else { last = (time, share); continue }
            let step = (share - before.share + 1.0005).truncatingRemainder(dividingBy: 1) - 0.0005
            guard abs(step) > 0.0005 else { continue }
            // How long the first one was up already isn't known.
            let earlier = before.time == film[0].time && Pace.shared?.isSlow == true ? 1 : 0.12
            let most = (time - before.time + earlier) / loop + 0.01
            // At a frame a second WindowServer runs ahead of a loop that is about to stand still.
            Check.that(
                step >= (Pace.shared?.isSlow == true ? -0.1 : -0.004) && step <= most,
                "\(when): from \(before.share.short) to \(share.short) in \((time - before.time).short)s", line: line)
            if way.count > 1, before.time > 0 { stood = max(stood, time - before.time) }
            last = (time, share)
        }
        // At the start and the end of a ramp a frame stays up for longer.
        let slow = Pace.shared?.longest ?? 0
        if slow > 0.2 {
            throttled += 1
        } else {
            Check.that(stood < 0.3, "\(when): stood still for \(stood.short)s, a plain video for \(slow.short)s", line: line)
        }
        return way
    }

    private static var throttled = 0
    /// How many different frames are enough to call it moving.
    static func enough(_ frames: Int) -> Int { Pace.shared?.isSlow == true ? 2 : frames }

    private static func isStill(_ host: Host, _ length: TimeInterval, _ when: String, line: Int = #line) {
        // A window at one frame a second still has the last one to come.
        if Pace.shared?.isSlow == true { wait(1.1) }
        guard let first = shot(host, when) else { return }
        for (time, shot) in host.film(length) {
            let difference = shot.difference(first)
            // The bar on its way makes 200 and more; WindowServer's own colours waver by 3 while another video plays.
            Check.that(difference.most <= 4, "\(when): still moves after \(time.short)s, by \(difference)", line: line)
        }
    }

    static func host(_ surface: Agent.Surface, _ mode: String = "default") throws -> Host {
        let answer = try agent.acquire(surface, mode)
        Check.that(answer.context != nil && answer.error == nil, "acquire: \(String(describing: answer.error))")
        Check.that(answer.took < 1.5, "acquire took \(answer.took.short)s")
        return Host(context: answer.context ?? 0, content: surface.size)
    }

    static func leave(_ surface: Agent.Surface, _ host: Host) throws {
        host.close()
        try agent.invalidate(surface)
    }

    // MARK: Stories

    private static func lockAndUnlock() throws {
        let surface = Agent.Surface()
        let host = try host(surface)
        wait(0.3)
        guard let file = Shot(file: stillA), let still = shot(host, "the still") else { return }
        still.save("still")
        Check.that(still.difference(file).mean < 2, "the still is off by \(still.difference(file))")
        Check.same(state().surfaces, 1, "surfaces")
        Check.same(state().revision, Int(revision), "revision")
        Check.same(state().playing, 0, "playing on the desktop")
        isStill(host, 0.6, "on the desktop")

        try agent.update(surface, "locked")
        report?(.locked(true))
        wait(0.05)
        let way = watch(host, 5, "locked", loop: 2, ground: still)
        let own = still.difference(file).mean.short
        print("     still and moving loop: mean \(worst.mean.short), most \(worst.most) of 255; still and file: mean \(own)")
        Check.that(Set(way.map { Int($0 * 60) }).count > enough(30), "it moves, \(Set(way.map { Int($0 * 60) }).count) different frames")
        Check.same(state().playing, 1, "playing")

        try agent.update(surface, "default")
        report?(.locked(false))
        let out = watch(host, 1.9, "running out", loop: 2)
        isStill(host, 1.2, "two seconds after unlocking")
        guard let held = shot(host, "held"), let share = held.share else { return Check.fail("no bar") }
        Check.same(state().playing, 0, "playing after unlocking")
        Check.that(!out.isEmpty && share > 0, "the desktop keeps the frame it stopped on, \(share.short)")

        if let surfaceOf = try agent.snapshot(surface), let snapshot = Shot(surfaceOf) {
            snapshot.save("snapshot")
            Check.that(snapshot.difference(held).mean < 2, "the snapshot is off by \(snapshot.difference(held))")
            Check.same([surfaceOf.width, surfaceOf.height], [Int(size.width), Int(size.height)], "size of the snapshot")
        } else {
            Check.fail("no snapshot")
        }

        isStill(host, Slot.patience + 1, "while the reader is let go")
        try agent.update(surface, "locked")
        let on = watch(host, 1, "locked again, with a new reader", loop: 2)
        Check.that(on.first.map { abs($0 - share) < 0.03 } == true, "goes on at \(on.first?.short ?? "?") instead of \(share.short)")

        for _ in 0..<4 {
            try agent.update(surface, "default")
            _ = watch(host, 0.5, "turning round while it runs out", loop: 2)
            try agent.update(surface, "locked")
            _ = watch(host, 0.4, "and back", loop: 2)
        }
        if let moving = try agent.snapshot(surface), let snapshot = Shot(moving) {
            Check.that(snapshot.hole == nil && snapshot.share != nil, "a snapshot while it moves")
        } else {
            Check.fail("no snapshot while it moves")
        }
        for turn in 1...2 {
            engine.queue.sync { engine.surfaces.forEach { $0.front.mend() } }
            _ = watch(host, 0.8, "the decoder is lost, \(turn)", loop: 2)
        }
        Check.same(state().playing, 1, "playing after the decoder came back")
        agent.connect()
        _ = watch(host, 0.6, "the agent hung up", loop: 2)
        try agent.update(surface, "default")
        wait(1.8)
        isStill(host, 0.5, "unlocked over a new connection")
        try leave(surface, host)
    }

    private static func newScenes() throws {
        try write(other: (stillA, loopA))
        let surface = Agent.Surface()
        let host = try host(surface)
        wait(0.3)
        let before = shot(host, "before")
        try write(other: (stillA, loopA))
        isStill(host, 0.5, "the same picture again")
        Check.same(state().revision, Int(revision), "acknowledged")

        for (still, name) in [(stillB, "b"), (stillA, "a"), (stillB, "b again"), (stillA, "a again")] {
            try write(other: (still, nil))
            let film = host.film(1.2)
            for (time, shot) in film {
                if let hole = shot.hole { shot.save("hole"); Check.fail("fading to \(name): \(hole) after \(time.short)s") }
            }
            guard let file = Shot(file: still), let last = film.last?.shot else { return Check.fail("no picture") }
            Check.that(last.difference(file).mean < 2, "\(name) is off by \(last.difference(file))")
            if let before, name == "b" {
                let between = film.filter { $0.shot.difference(before).mean > 4 && $0.shot.difference(last).mean > 4 }
                Check.that(
                    between.count >= (Pace.shared?.isSlow == true ? 0 : 3), "a cross-fade, not a cut: \(between.count) pictures in between")
            }
            Check.same(state().revision, Int(revision), "acknowledged \(name)")
        }

        // Only the loop is new: nothing to see until the lock.
        try write(other: (stillA, loopA))
        isStill(host, 0.6, "a loop came")
        try write(other: (stillA, nil))
        try agent.update(surface, "locked")
        isStill(host, 0.6, "locked without a loop")
        try write(other: (stillA, loopA))
        let started = watch(host, 1.4, "the loop came while locked", loop: 2)
        Check.that(started.first.map { $0 < 0.12 } == true, "it starts from its first frame, not at \(started.first?.short ?? "?")")
        Check.that((started.last ?? 0) > 0.15, "and moves")

        // Another picture on the lock screen: fades over and moves on.
        try write(other: (stillB, loopB))
        for (time, shot) in host.film(1.0) {
            if let hole = shot.hole { shot.save("hole"); Check.fail("another picture while locked: \(hole) after \(time.short)s") }
        }
        let way = watch(host, 1.5, "the new one moves", loop: 3)
        Check.that(Set(way.map { Int($0 * 90) }).count > enough(15), "it moves")
        // Several at once: only the last one stays.
        for picture in [(stillA, loopA), (stillB, loopB), (stillA, loopA)] { try write(other: picture); wait(0.05) }
        for (time, shot) in host.film(2.5) {
            if let hole = shot.hole { shot.save("hole"); Check.fail("three at once: \(hole) after \(time.short)s") }
        }
        if let file = Shot(file: stillA), let last = shot(host, "after three at once") {
            Check.that(last.difference(file, whole: false).mean < 2.5, "the last one is up, off by \(last.difference(file, whole: false))")
        }
        Check.same(state().revision, Int(revision), "acknowledged the last one")

        // Written while the process was suspended: no notification, only the agent's next message.
        try agent.update(surface, "default")
        wait(1.8)
        try write(other: (stillB, loopB), tell: false)
        wait(0.4)
        Check.same(state().revision, Int(revision) - 1, "nothing said yet")
        try agent.update(surface, "locked")
        wait(1.2)
        if let file = Shot(file: stillB), let last = shot(host, "the scene it slept through") {
            Check.that(last.difference(file, whole: false).mean < 2.5, "off by \(last.difference(file, whole: false))")
        }
        Check.same(state().revision, Int(revision), "acknowledged with the agent's next message")

        // A broken file leaves everything as it was.
        try Data("{ \"version\": 1, ".utf8).write(to: URL(fileURLWithPath: Places.scene), options: .atomic)
        notify_post(Names.sceneChanged)
        _ = watch(host, 0.6, "a broken scene", loop: 3)
        Check.same(state().problem, 2, "problem")
        try write(other: (stillB, loopB))
        wait(1) { state().problem == 0 }
        Check.same(state().problem, 0, "problem gone")
        try leave(surface, host)
    }

    static func stage(of surface: Agent.Surface) -> Stage? { engine.surfaces.first { $0.id == surface.id } }

    private static func quietLock() throws {
        try write(other: (stillA, loopA))
        let surface = Agent.Surface()
        let host = try host(surface)
        wait(0.3)
        engine.queue.sync { levels = [.locked(true)] }
        try agent.update(surface, "default")
        wait(0.4)
        Check.same(state().playing, 0, "playing before the lock has settled")
        wait(1) { state().playing == 1 }
        Check.same(state().playing, 1, "playing when only the session says it is locked")
        report?(.locked(false))
        wait(1.8)
        Check.same(state().playing, 0, "playing after unlocking")

        report?(.locked(true))
        wait(0.5)
        report?(.locked(false))
        report?(.locked(true))
        wait(0.4)
        Check.same(state().playing, 0, "playing by the time of the lock before")
        wait(1) { state().playing == 1 }
        Check.same(state().playing, 1, "playing after the second lock")
        report?(.locked(false))
        try leave(surface, host)
    }

    private static func reuse() throws {
        try write(other: (stillA, loopA))
        let surface = Agent.Surface()
        let host = try host(surface, "locked")
        wait(2) { engine.queue.sync { stage(of: surface)?.front.hasMoved == true } }
        guard let slot = engine.queue.sync(execute: { stage(of: surface)?.front }) else { return Check.fail("no slot") }
        wait(0.4)
        engine.queue.sync {
            // Its flush is still running when the slot is emptied.
            slot.mend()
            slot.clear()
        }
        wait(0.5)
        // The film is covered until its next first frame. Without the cover only the plain ground may be seen.
        engine.queue.sync { Stage.commit { slot.layer.sublayers?.last?.opacity = 1 } }
        wait(1.2)
        Check.that(shot(host, "an empty slot")?.share == nil, "the frame of the picture before is still in it")
        try leave(surface, host)
    }

    private static func duringFade() throws {
        try write(other: (stillA, loopA))
        let surface = Agent.Surface()
        let host = try host(surface, "locked")
        wait(2) { engine.queue.sync { stage(of: surface)?.front.hasMoved == true } }
        try write(other: (stillB, loopB))
        wait(1.5) {
            engine.queue.sync {
                guard let front = stage(of: surface)?.front, front.loop?.path == loopB, front.hasMoved else { return false }
                // Losing the decoder four times in a row makes it give up, long before the fade is over.
                for _ in 0..<4 { front.mend() }
                return true
            }
        }
        Check.same(state().problem, 4, "problem")
        notify_post(Names.sceneChanged)
        // The outgoing picture still moves until the fade is over.
        wait(Stage.fade + 0.6)
        Check.same(state().playing, 1, "playing after the fade")
        Check.same(state().problem, 0, "problem after the fade")
        try leave(surface, host)
    }

    private static func suspended() throws {
        try write(other: (stillA, loopA))
        let surface = Agent.Surface()
        let host = try host(surface, "locked")
        let way = watch(host, 1, "acquired while locked", loop: 2)
        Check.that((way.last ?? 0) > 0.1, "it moves")
        try agent.update(surface, "locked", "suspended")
        wait(0.06)
        isStill(host, 0.6, "suspended")
        try agent.update(surface, "locked")
        _ = watch(host, 0.6, "awake again", loop: 2)
        report?(.displaysAsleep(true))
        wait(0.06)
        isStill(host, 0.4, "displays asleep")
        report?(.displaysAsleep(false))
        _ = watch(host, 0.6, "displays awake", loop: 2)
        report?(.resting(true))
        wait(1.7)
        isStill(host, 0.4, "Low Power Mode")
        report?(.resting(false))
        report?(.locked(true))
        _ = watch(host, 0.5, "power again", loop: 2)
        report?(.locked(false))
        wait(1.7)
        isStill(host, 0.4, "unlocked, and the agent says nothing")
        try leave(surface, host)
    }

    private static func severalSurfaces() throws {
        let main = CGMainDisplayID()
        guard let uuid = Engine.uuid(of: main) else { return Check.fail("no UUID for the main display") }
        try write(displays: [uuid: (stillB, loopB)], other: (stillA, loopA))
        wait(Engine.grace + 1.5) { state().surfaces == 0 }
        let (one, two) = (Agent.Surface(display: main), Agent.Surface(display: main))
        let preview = Agent.Surface(display: main, size: CGSize(width: 320, height: 200), scale: 1, preview: true)
        let contexts = [one, two, preview].compactMap { try? agent.acquire($0).context }
        Check.same(Set(contexts).count, 3, "a context for each")
        Check.same(state().surfaces, 3, "surfaces")
        let hosts = zip(contexts, [one, two, preview]).map { Host(context: $0, content: $1.size) }
        wait(0.3)
        let (fileA, fileB) = (Shot(file: stillA)!, Shot(file: stillB)!)
        for host in hosts.prefix(2) { Check.that(shot(host, "own entry")?.difference(fileB).mean ?? 99 < 2, "the display's own picture") }
        Check.that(
            shot(hosts[2], "preview")?.difference(fileA, whole: false).mean ?? 99 < 4, "the preview shows the picture for all others")
        Check.that((watch(hosts[2], 0.8, "a preview", loop: 2).last ?? 0) > 0.05, "and moves")
        try agent.update(two, "locked")
        report?(.locked(true))
        _ = watch(hosts[1], 0.9, "the Space that is up", loop: 3)
        isStill(hosts[0], 0.5, "the Space nobody sees")
        report?(.locked(false))

        // Gone and back within the grace: the same context, nothing is made anew.
        try agent.invalidate(one)
        wait(1)
        Check.same(try agent.acquire(one).context, contexts[0], "back in time")
        wait(Engine.grace + 0.5)
        Check.same(state().surfaces, 3, "still there")
        isStill(hosts[0], 0.2, "and up")
        // Another size of the same surface.
        var larger = one
        larger.size = CGSize(width: 1600, height: 1000)
        try agent.update(larger, "default")
        wait(0.8)
        let wide = Host(context: contexts[0], content: larger.size)
        wait(0.2)
        Check.that(shot(wide, "larger")?.difference(fileB).mean ?? 99 < 3, "it fills the new size")
        wide.close()
        for (surface, host) in zip([one, two, preview], hosts) { try leave(surface, host) }
        wait(Engine.grace + 1.5) { state().surfaces == 0 }
        Check.same(state().surfaces, 0, "all gone")
        Check.same(state().playing, 0, "nothing plays")
        Check.same(state().revision, Int(revision), "revision without surfaces")
    }

    private static func files() throws {
        let files = FileManager.default
        let copies = Videos.folder.appendingPathComponent("gone")
        try? files.removeItem(at: copies)
        try files.createDirectory(at: copies, withIntermediateDirectories: true)
        let (still, loop) = (copies.appendingPathComponent("x.png").path, copies.appendingPathComponent("x.mov").path)
        try files.copyItem(atPath: stillA, toPath: still)
        try files.copyItem(atPath: loopA, toPath: loop)
        try write(other: (still, loop))
        let surface = Agent.Surface()
        let host = try host(surface, "locked")
        _ = watch(host, 0.5, "before they go", loop: 2)
        try files.removeItem(at: copies)
        _ = watch(host, 4.2, "deleted while it plays, two turns", loop: 2)
        Check.same(state().playing, 1, "goes on without its file")
        try agent.update(surface, "default")
        wait(1.6 + Slot.patience + 0.5)
        try agent.update(surface, "locked")
        _ = watch(host, 0.8, "opened again without its file", loop: 2)
        print("     without its file, after the reader was let go: \(state())")

        // The scene was acknowledged while its still was there. A new surface has nothing to show.
        let empty = Agent.Surface()
        try agent.acquire(empty)
        Check.same(state().problem, 3, "a surface without a still")
        Check.that(state().revision != Int(revision), "it is acknowledged all the same")
        try agent.invalidate(empty)
        var larger = surface
        larger.size = CGSize(width: 1600, height: 1000)
        try agent.update(larger, "locked")
        wait(0.4)
        let again = try agent.acquire(larger, "locked")
        Check.that(again.took < 1, "it has grown, and the still that is up counts for nothing, \(again.took.short)s")
        try agent.update(surface, "locked")

        try write(other: (stillA, copies.path + "/none.mov"))
        wait(1.2)
        Check.same(state().problem, 4, "a loop that isn't there")
        _ = shot(host, "a loop that isn't there")
        try Data("no video".utf8).write(to: Videos.folder.appendingPathComponent("bad.mov"))
        try write(other: (stillB, Videos.folder.appendingPathComponent("bad.mov").path))
        wait(1.4)
        Check.same(state().problem, 4, "a loop that isn't a video")
        Check.that(shot(host, "a loop that isn't a video")?.difference(Shot(file: stillB)!).mean ?? 99 < 2, "its still is up")
        try write(other: (stillB, nil))
        wait(0.6)
        Check.same(state().problem, 0, "a picture that needs no loop")
        let up = revision
        try write(other: (copies.path + "/none.heic", nil))
        wait(1)
        Check.same(state().problem, 3, "a still that isn't there")
        Check.same(state().revision, Int(up), "isn't acknowledged")
        Check.that(shot(host, "a still that isn't there")?.difference(Shot(file: stillB)!).mean ?? 99 < 2, "the old one stays")
        try write(other: (stillB, nil))
        wait(0.6)
        Check.same(state().problem, 0, "back to the still that is up")
        Check.same(state().revision, Int(revision), "acknowledged")
        try write(other: (copies.path + "/none.heic", nil))
        wait(0.6)
        try write(other: (stillB, Videos.folder.appendingPathComponent("bad.mov").path))
        wait(0.6)
        Check.same(state().problem, 4, "back to it with a loop that isn't a video")
        try write(other: (copies.path + "/none.heic", nil))
        wait(0.6)
        let late = Agent.Surface()
        let answer = try agent.acquire(late)
        Check.that(
            answer.context != nil && answer.took > 1.8 && answer.took < 2.5,
            "an answer after two seconds at the latest, \(answer.took.short)s")
        try write(other: (stillA, loopA))
        wait(1.2)
        let second = Host(context: answer.context ?? 0, content: late.size)
        wait(0.2)
        Check.that(
            shot(second, "a picture that comes later")?.difference(Shot(file: stillA)!, whole: false).mean ?? 99 < 2,
            "it shows up after all")
        Check.same(state().problem, 0, "all is well again")
        try leave(late, second)
        try leave(surface, host)
    }

    private static func crop() throws {
        // The right half of a wide video fills a surface of the same shape as that half.
        let wide = CGSize(width: 1600, height: 500)
        let loop = try Videos.loop("wide", in: Videos.folder, seed: 2, size: wide, frames: 60)
        let context = CGContext(
            data: nil, width: 800, height: 500, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!,
            bitmapInfo: CGImageAlphaInfo.noneSkipFirst.rawValue
        )!
        context.translateBy(x: -800, y: 0)
        Videos.draw(seed: 2, share: 0, in: context, wide)
        let still = Videos.folder.appendingPathComponent("wide.png")
        let target = CGImageDestinationCreateWithURL(still as CFURL, "public.png" as CFString, 1, nil)!
        CGImageDestinationAddImage(target, context.makeImage()!, nil)
        CGImageDestinationFinalize(target)
        try write(other: (still.path, loop), crop: [0.5, 0, 0.5, 1])
        let surface = Agent.Surface(size: CGSize(width: 800, height: 500))
        let host = try host(surface)
        wait(0.3)
        guard let before = shot(host, "cropped still") else { return }
        try agent.update(surface, "locked")
        wait(0.7)
        guard let after = shot(host, "cropped loop") else { return }
        before.save("crop-still")
        after.save("crop")
        let difference = after.difference(before, whole: false)
        Check.that(difference.mean < 2, "the part that is seen is off by \(difference)")
        try agent.update(surface, "default")
        wait(1.8)
        if let taken = try agent.snapshot(surface).flatMap({ Shot($0) }) {
            Check.that(taken.difference(before, whole: false).mean < 2, "and the snapshot by \(taken.difference(before, whole: false))")
        } else {
            Check.fail("no snapshot")
        }
        try write(other: (still.path, nil), crop: [0.5, 0, 0.5, 1])
        wait(0.6)
        Check.same(state().revision, Int(revision), "acknowledged without a loop")
        if let held = shot(host, "the loop is dropped"), let taken = try agent.snapshot(surface).flatMap({ Shot($0) }) {
            Check.that(held.difference(before, whole: false).mean < 2, "its frame jumps by \(held.difference(before, whole: false))")
            Check.that(taken.difference(before, whole: false).mean < 2, "and the snapshot by \(taken.difference(before, whole: false))")
        } else {
            Check.fail("no snapshot without a loop")
        }
        try leave(surface, host)
    }
}
