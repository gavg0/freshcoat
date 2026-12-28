import AVFoundation

/// Notifications that get lost, and things that come in the middle of others.
extension PictureTests {
    static func laggingSession() throws {
        try write(other: (stillA, loopA))
        let surface = Agent.Surface()
        let host = try host(surface)
        let says = { (events: [Playback.Event]) in engine.queue.sync { always = events } }
        says([.locked(false), .sessionAway(false)])
        try agent.update(surface, "locked")
        report?(.locked(true))
        wait(0.5)
        Check.same(state().playing, 1, "playing while the session doesn't know of the lock yet")
        says([.locked(true), .sessionAway(false)])
        wait(Engine.lag)
        Check.same(state().playing, 1, "playing when it does")
        says([.locked(false), .sessionAway(false)])
        wait(4.5) { state().playing == 0 }
        Check.same(state().playing, 0, "playing after an unlock nobody announced")

        try agent.update(surface, "locked")
        report?(.sessionAway(true))
        wait(0.2)
        Check.same(state().playing, 0, "playing while somebody else is there")
        wait(Engine.lag + 1) { state().playing == 1 }
        Check.same(state().playing, 1, "playing after coming back unannounced")
        says([])
        try leave(surface, host)
    }

    static func ahead() throws {
        try write(other: (stillA, loopA))
        let surface = Agent.Surface()
        let host = try host(surface, "locked")
        wait(2) { engine.queue.sync { stage(of: surface)?.front.hasMoved == true } }
        guard let slot = engine.queue.sync(execute: { stage(of: surface)?.front }) else { return Check.fail("no slot") }
        wait(1)
        let time = { CMTimebaseGetTime(slot.timebase).seconds }
        // Nobody took frames for an hour and a half turn.
        engine.queue.sync { _ = CMTimebaseSetTime(slot.timebase, time: CMTime(seconds: time() + 3601, preferredTimescale: 600)) }
        let began = Date()
        var longest = 0.0
        wait(3) {
            let asked = Date()
            engine.queue.sync {}
            longest = max(longest, -asked.timeIntervalSinceNow)
            return time() < 3600
        }
        Check.that(longest < 0.5, "the queue was busy for \(longest.short)s")
        Check.that(time() < 100, "it reads every turn it missed, \((-began.timeIntervalSinceNow).short)s later at \(time().short)s")
        // The frames read ahead were due within the hour, so the last of them comes up first.
        wait(1.2)
        let way = watch(host, 2, "after an hour", loop: 2)
        Check.that(Set(way.map { Int($0 * 60) }).count > enough(15), "it moves")
        if Pace.shared?.isSlow == false, let share = shot(host, "after an hour")?.share {
            let due = engine.queue.sync { slot.position.seconds / 2 }
            let off = abs(share - due)
            Check.that(min(off, 1 - off) < 0.1, "what is up is \(share.short), what is due \(due.short)")
        }

        engine.queue.async { Thread.sleep(forTimeInterval: 6) }
        wait(5.6)
        let held = shot(host, "nothing is read")?.share
        wait(0.6)
        let next = host.film(0.8).compactMap(\.shot.share)
        if Pace.shared?.isSlow == false, let held, let first = next.first(where: { abs($0 - held) > 0.001 }) {
            let step = (first - held + 1).truncatingRemainder(dividingBy: 1)
            Check.that(step < 0.25, "it stood at \(held.short) and goes on at \(first.short)")
        }
        Check.that(time() < 100, "at \(time().short)s")

        engine.queue.sync {
            let before = time()
            CMTimebaseSetTime(slot.timebase, time: CMTime(seconds: before + 3601, preferredTimescale: 600))
            slot.mend()
            Check.that(time() < before + 3, "the decoder was lost at \(before.short)s and it goes on at \(time().short)s")
        }
        wait(1)
        Check.that(Set(watch(host, 1, "after the decoder was lost", loop: 2).map { Int($0 * 60) }).count > enough(8), "it moves")
        try leave(surface, host)
    }

    static func unseen() throws {
        try write(other: (stillA, loopA))
        let surface = Agent.Surface()
        let host = try host(surface)
        wait(2) { engine.queue.sync { stage(of: surface)?.front.loop != nil } }
        engine.queue.sync {
            // Locked and unlocked before the first frame was up.
            guard let slot = stage(of: surface)?.front else { return }
            slot.follow(.play)
            slot.follow(.stop)
            Check.that(slot.holdsReader && !slot.hasMoved, "it was read, and nobody saw it")
        }
        try write(other: (stillA, loopB))
        wait(2) { engine.queue.sync { stage(of: surface)?.front.loop?.path == loopB } }
        try agent.update(surface, "locked")
        wait(2) { engine.queue.sync { stage(of: surface)?.front.hasMoved == true } }
        wait(Pace.shared?.isSlow == true ? 1.2 : 0.4)
        guard let file = Shot(file: stillB), let up = shot(host, "the new loop") else { return Check.fail("no picture") }
        Check.that(up.difference(file, whole: false).mean < 2.5, "the loop before is up, off by \(up.difference(file, whole: false))")
        try leave(surface, host)
    }

    static func breaksLeaving() throws {
        try write(other: (stillA, loopA))
        let surface = Agent.Surface()
        let host = try host(surface, "locked")
        wait(2) { engine.queue.sync { stage(of: surface)?.front.hasMoved == true } }
        wait(0.8)
        try write(other: (stillA, nil))
        wait(1) { state().revision == Int(revision) }
        engine.queue.sync {
            guard let slot = stage(of: surface)?.front else { return }
            Check.same(slot.state, .runningOut, "state")
            for _ in 0..<4 { slot.mend() }
            Check.same(slot.state, .holding, "state after losing the decoder")
            Check.that(slot.loop == nil && !slot.isBroken, "the loop that was dropped is still there")
        }
        Check.same(state().problem, 0, "problem of a picture without a loop")
        try leave(surface, host)
    }

    static func growing() throws {
        let still = try Videos.still("large", in: Videos.folder, seed: 2, size: CGSize(width: 2400, height: 1500))
        let picture = Scene.Picture(still: still, loop: nil)
        for isFirst in [true, false] {
            guard
                let stage = engine.queue.sync(execute: {
                    Stage(id: UUID(), display: 0, preview: false, size: CGSize(width: 600, height: 375), scale: 1, queue: engine.queue)
                })
            else { return Check.fail("no context") }
            if !isFirst {
                engine.queue.sync { stage.show(.init(still: stillA, loop: nil), revision: 1) }
                wait(2) { engine.queue.sync { stage.isUp } }
            }
            engine.queue.sync {
                stage.show(picture, revision: 2)
                _ = stage.place(display: 0, preview: false, size: CGSize(width: 1200, height: 750), scale: 2)
                stage.show(picture, revision: 2)
            }
            let width = { engine.queue.sync { stage.front.still.map(CVPixelBufferGetWidth) ?? 0 } }
            wait(4) { width() == 2400 }
            Check.same(width(), 2400, isFirst ? "width of the first still" : "width of the next one")
            wait(Stage.fade + 0.4)
            Check.that(engine.queue.sync { stage.picture == picture && stage.revision == 2 && stage.problem == .none }, "it is up")
            engine.queue.sync { stage.tearDown() }
        }
    }
}
