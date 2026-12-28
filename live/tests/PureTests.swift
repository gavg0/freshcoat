import CoreMedia
import Foundation

enum PureTests {
    static func run() {
        Check.group("scene", scene)
        Check.group("scene, broken files", brokenScene)
        Check.group("scene, crop", crop)
        Check.group("ramp", ramp)
        Check.group("loop clock", loopClock)
        Check.group("state bits", stateBits)
        Check.group("log file", logFile)
        Check.group("metal guard", metalGuard)
    }

    private static func scene() throws {
        let file = """
            { "version": 1, "revision": 65537, "later": { "x": 1 },
              "displays": { "aaaaaaaa-0000-4000-8000-00000000000b": { "still": "/a.heic", "loop": "/a.mov", "mood": 3 },
                "X": { "still": "/b.heic", "loop": null } },
              "other": { "still": "/c.heic" } }
            """
        let scene = try Scene(Data(file.utf8))
        Check.same(scene.revision, 1, "a revision past 65535")
        let one = Scene.Picture(still: "/a.heic", loop: "/a.mov")
        Check.same(scene.picture(for: "AAAAAAAA-0000-4000-8000-00000000000B"), one, "listed display")
        Check.same(scene.picture(for: "aaaaaaaa-0000-4000-8000-00000000000b"), one, "listed display in small letters")
        Check.same(scene.picture(for: "X"), .init(still: "/b.heic", loop: nil), "a display that stands still")
        Check.same(scene.picture(for: "NEW")?.still, "/c.heic", "unlisted display")
        Check.same(scene.picture(for: nil)?.still, "/c.heic", "no display")
        Check.same(scene.picture(for: "X", preview: true)?.still, "/c.heic", "preview")
    }

    private static func brokenScene() {
        for file in [
            "", "{", "[]", "{}", #"{"version":2,"revision":1,"other":{"still":"/a"}}"#, #"{"version":1,"other":{"still":"/a"}}"#,
            #"{"version":1,"revision":1,"displays":{}}"#, #"{"version":1,"revision":1,"other":{"still":"relative"}}"#,
        ] {
            Check.that((try? Scene(Data(file.utf8))) == nil, "read although broken: \(file)")
        }
        let half = try? Scene(
            Data(#"{"version":1,"revision":1,"displays":{"A":{"loop":"/a"},"B":5},"other":{"still":"/o","loop":"x"}}"#.utf8))
        Check.same(half?.picture(for: "A")?.still, "/o", "an entry without a still falls back")
        Check.same(half?.other?.loop, nil, "a loop that isn't a path")
    }

    private static func crop() {
        let crop = { (value: Any) in Scene.Picture(["still": "/a", "crop": value])?.crop }
        Check.same(crop([0.25, 0, 0.5, 1]), CGRect(x: 0.25, y: 0, width: 0.5, height: 1))
        Check.same(crop([0, 0, 1, 1]), nil, "all of it")
        Check.same(crop([0.5, 0.5, 0.8, 0.8]), CGRect(x: 0.5, y: 0.5, width: 0.5, height: 0.5), "past the edge")
        for bad in [[0, 0, 0, 1], [0, 0, 1], [2, 2, 1, 1], "x", [0.1, 0.1, -0.5, 0.5]] as [Any] { Check.same(crop(bad), nil, "\(bad)") }
    }

    private static func ramp() {
        let up = Ramp(to: 1, from: 0, at: 10)
        Check.same(up.rate(at: 10), 0)
        Check.same(up.rate(at: 10.6), 1)
        Check.that(up.rate(at: 10.3) < 0.5, "easing in starts slowly")
        let down = Ramp(to: 0, from: 1, at: 20)
        Check.same(down.rate(at: 20), 1)
        Check.same(down.rate(at: 21.5), 0)
        Check.that(down.isDone(at: 21.5) && !down.isDone(at: 21.4), "1.5 s down")
        for ramp in [up, down] {
            var last = ramp.from
            for step in 0...200 {
                let rate = ramp.rate(at: ramp.start + Double(step) / 100)
                Check.that((0...1).contains(rate) && (ramp.to > ramp.from ? rate >= last : rate <= last), "one way only")
                Check.that(abs(rate - last) < 0.05, "no jump at \(step)")
                last = rate
            }
        }
        let half = down.rate(at: 20.5)
        let back = Ramp(to: 1, from: half, at: 20.5)
        Check.same(back.rate(at: 20.5), half, "turning round keeps the rate")
        Check.that(back.length < 0.6 && back.length > 0, "and takes only the rest of the way")
        Check.same(Ramp(to: 0, from: 0, at: 1).rate(at: 1), 0, "nothing to do")
        Check.that(down.rate(at: 19) == 1 && down.rate(at: 99) == 0, "outside of it")
    }

    private static func loopClock() {
        let time = { CMTime(seconds: $0, preferredTimescale: 600) }
        var clock = LoopClock(now: time(5), position: time(5))
        Check.same(clock.due(time(5)), time(5))
        // Four seconds of file, read ahead by one, three times round.
        var last = CMTime.negativeInfinity
        clock = LoopClock(now: .zero, position: .zero)
        for turn in 0..<3 {
            for frame in 0..<120 {
                let due = clock.due(CMTime(value: CMTimeValue(frame), timescale: 30))
                Check.that(due > last, "goes forward")
                if last.isNumeric { Check.same((due - last).seconds.short, (1.0 / 30).short, "gapless") }
                last = due
                clock.handed(until: due + CMTime(value: 1, timescale: 30))
            }
            Check.same(clock.end, time(Double(turn + 1) * 4))
            clock.nextTurn(now: time(Double(turn) * 4 + 3))
            Check.same(clock.position(at: time(Double(turn) * 4 + 3)), time(3), "still in the turn that is up")
        }
        Check.same(clock.position(at: time(12.5)), time(0.5))
        Check.that(clock.turns.count <= 2, "old turns are dropped, \(clock.turns.count)")
        // Let go at 12.5 s and opened again there: what is read next is due now.
        let again = LoopClock(now: time(12.5), position: clock.position(at: time(12.5)))
        Check.same(again.due(time(0.5)), time(12.5), "nothing jumps")
        Check.same(again.position(at: time(13)), time(1))
        Check.same(again.position(at: .zero), .zero, "never before the start")
        // Nothing was read for a while, and the time went on past the end of the file.
        let alone = LoopClock(now: time(3), position: time(3))
        for (now, up) in [(3.5, 3.5), (4, 0), (5, 1), (8, 0), (13.5, 1.5)] {
            Check.same(alone.position(at: time(now), in: time(4)), time(up), "at \(now) in a file of four seconds")
        }
        Check.same(alone.position(at: time(9), in: .zero), time(9), "a length nobody knows")
    }

    private static func stateBits() {
        var state = LiveState(revision: 0xBEEF, surfaces: 3, playing: 2, problem: .loop)
        Check.same(state.bits, 0x0000_0104_0203_BEEF)
        state = LiveState(revision: 1, surfaces: 400, playing: 300, problem: .none)
        Check.same(state.bits, 0x0000_0100_FFFF_0001, "more than fits")
        Check.same((0...5).compactMap(Problem.init).map(\.rawValue), [0, 1, 2, 3, 4, 5])
        let name = "dev.gavg.freshcoat.live.tests.\(getpid())"
        StatePublisher(name: name).publish(.init())
        let publisher = StatePublisher(name: name)
        publisher.publish(.init(revision: 7, surfaces: 1, playing: 1, problem: .none))
        var token: Int32 = 0
        var read: UInt64 = 0
        notify_register_check(name, &token)
        notify_get_state(token, &read)
        notify_cancel(token)
        Check.same(read, 0x0000_0100_0101_0007, "through notifyd")
        withExtendedLifetime(publisher) {}
    }

    private static func logFile() throws {
        let folder = Places.documents.appendingPathComponent("log-test")
        try? FileManager.default.removeItem(at: folder)
        let log = LogFile(folder: folder, limit: 2000)
        for line in 0..<100 { log.write("line \(line) of the test") }
        log.flush()
        let now = try String(contentsOf: folder.appendingPathComponent("extension.log"), encoding: .utf8)
        let before = try String(contentsOf: folder.appendingPathComponent("extension.1.log"), encoding: .utf8)
        Check.that(now.utf8.count <= 2000 && before.utf8.count <= 2000, "\(now.utf8.count) and \(before.utf8.count) bytes")
        Check.that(now.contains("line 99 of the test") && now.hasSuffix("\n"), "the last line is in it")
        Check.same(try FileManager.default.contentsOfDirectory(atPath: folder.path).count, 2, "files")
        let next = LogFile(folder: folder, limit: 2000)
        next.write("the next process")
        next.flush()
        let grown = try String(contentsOf: folder.appendingPathComponent("extension.log"), encoding: .utf8)
        Check.that(grown.hasPrefix(now) || grown.utf8.count < 200, "goes on where the last one stopped")
    }

    private static func metalGuard() throws {
        Check.same(MetalGuard.folders(cache: "/c/C", bundle: "a.b"), ["/c/C/a.b/com.apple.metal"], "outside the sandbox")
        Check.same(
            MetalGuard.folders(cache: "/c/C/a.b", bundle: "a.b"), ["/c/C/a.b/a.b/com.apple.metal", "/c/C/a.b/com.apple.metal"], "inside")
        let folder = Places.documents.appendingPathComponent("metal-test/x/archiveUsage.db").path
        try FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)
        FileManager.default.createFile(atPath: folder + "/lock.mdb", contents: Data([1]))
        MetalGuard.block(folder)
        var info = stat()
        Check.that(
            lstat(folder, &info) == 0 && info.st_mode & S_IFMT == S_IFREG && info.st_mode & 0o222 == 0, "a read-only file is in its place")
        MetalGuard.block(folder)
        Check.that(lstat(folder, &info) == 0 && info.st_mode & S_IFMT == S_IFREG, "and stays")
    }
}
