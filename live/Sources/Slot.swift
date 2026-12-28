// Parts follow LiveWall and Phosphene, see ../NOTICE.md.
import AVFoundation
import QuartzCore

/// One picture on a surface: the still, and its loop in a layer above it. Everything runs on the engine's queue.
final class Slot {
    enum State: Equatable {
        case holding, starting, moving, runningOut
    }

    /// How long a held picture keeps its reader and the frames read ahead.
    static let patience: TimeInterval = ProcessInfo.processInfo.environment["FRESHCOAT_LIVE_PATIENCE"].flatMap(Double.init) ?? 20
    /// How far showing may get ahead of reading before it waits for it.
    private static let lead = CMTime(seconds: 1, preferredTimescale: 600)

    let layer = CALayer()
    private let picture = AVSampleBufferDisplayLayer()
    private let film = AVSampleBufferDisplayLayer()
    let name: String
    private let queue: DispatchQueue
    let timebase: CMTimebase
    private var renderer: AVSampleBufferVideoRenderer { film.sampleBufferRenderer }

    private(set) var state = State.holding
    private(set) var still: CVPixelBuffer?
    private(set) var loop: LoopFile?
    /// The loop the frame that is up comes from. It stays when the loop is dropped, for its frame does too.
    private(set) var source: LoopFile?
    /// The loop has been on screen, so what is up is one of its frames.
    private(set) var hasMoved = false
    private(set) var isBroken = false
    var changed: () -> Void = {}

    private var reader: LoopReader?
    private var clock: LoopClock?
    private var ramp: Ramp?
    private var beat: DispatchSourceTimer?
    private var letGo: DispatchWorkItem?
    private var looking: DispatchWorkItem?
    private var flushing = false
    private var wipes = false
    private var clearing = false
    private var stillWaits = false
    private var dropsLoop = false
    private var failures = 0
    private var losses = 0
    private var lastLoss: CFTimeInterval = 0
    private var observers: [NSObjectProtocol] = []

    init(name: String, queue: DispatchQueue) {
        self.name = name
        self.queue = queue
        var made: CMTimebase?
        CMTimebaseCreateWithSourceClock(allocator: nil, sourceClock: CMClockGetHostTimeClock(), timebaseOut: &made)
        timebase = made!
        CMTimebaseSetTime(timebase, time: .zero)
        CMTimebaseSetRate(timebase, rate: 0)
        film.controlTimebase = timebase
        film.preventsDisplaySleepDuringVideoPlayback = false
        film.opacity = 0
        layer.masksToBounds = true
        layer.contentsGravity = .resizeAspectFill
        for part in [picture, film] {
            part.videoGravity = .resizeAspectFill
            part.isOpaque = true
            Self.keepOutOfOverlays(part)
            layer.addSublayer(part)
        }
        for name in [
            AVSampleBufferVideoRenderer.didFailToDecodeNotification,
            AVSampleBufferVideoRenderer.requiresFlushToResumeDecodingDidChangeNotification,
        ] {
            observers.append(
                NotificationCenter.default.addObserver(forName: name, object: renderer, queue: nil) { [weak self] _ in
                    self?.queue.async { self?.mendIfNeeded() }
                })
        }
    }

    deinit {
        observers.forEach(NotificationCenter.default.removeObserver)
        beat?.cancel()
    }

    var isMoving: Bool { state == .moving || state == .starting }
    var isReady: Bool { picture.isReadyForDisplay }
    var rate: Double { CMTimebaseGetRate(timebase) }
    /// The time in the loop that is up.
    var position: CMTime { clock?.position(at: CMTimebaseGetTime(timebase), in: source?.length ?? .positiveInfinity) ?? .zero }
    var holdsReader: Bool { reader != nil }

    // MARK: What it shows

    /// Inside a transaction.
    func lay(_ frame: CGRect, scale: CGFloat) {
        layer.frame = frame
        picture.frame = layer.bounds
        film.frame = source?.frame(filling: layer.bounds) ?? layer.bounds
        for part in [layer, picture, film] { part.contentsScale = scale }
    }

    func show(_ still: CVPixelBuffer) throws {
        self.still = still
        // A video layer gets its frame a moment after its context is up, this one is there with it.
        Stage.commit { self.layer.contents = CVPixelBufferGetIOSurface(still)?.takeUnretainedValue() }
        guard !clearing else { return stillWaits = true }
        picture.sampleBufferRenderer.enqueue(try Stills.sample(still))
    }

    /// The loop for the next time it moves. One that has already moved can only be followed by another one through a fade.
    func use(_ loop: LoopFile?) {
        // Running out still needs the one it has.
        dropsLoop = loop == nil && state != .holding
        if dropsLoop { return runOut() }
        // It was read, but never seen: the next one starts from its own first frame.
        if !hasMoved, clock != nil { empty() }
        self.loop = loop
        isBroken = false
        failures = 0
        guard loop != nil || !hasMoved else { return }
        source = loop
        Stage.commit { self.film.frame = loop?.frame(filling: self.layer.bounds) ?? self.layer.bounds }
    }

    func clear() {
        Stage.commit {
            self.film.opacity = 0
            self.layer.contents = nil
        }
        empty()
        clearing = true
        picture.sampleBufferRenderer.flush(removingDisplayedImage: true) { [weak self] in
            self?.queue.async { self?.cleared() }
        }
        (still, loop, source) = (nil, nil, nil)
        (hasMoved, isBroken, stillWaits, dropsLoop, failures) = (false, false, false, false, 0)
    }

    /// Nothing of what was read stays, and time starts again.
    private func empty() {
        state = .holding
        cut()
        close()
        looking?.cancel()
        looking = nil
        flush(removingImage: true)
        CMTimebaseSetTime(timebase, time: .zero)
        clock = nil
    }

    // MARK: How it moves

    func follow(_ motion: Motion) {
        switch motion {
        case .play: play()
        case .runOut: runOut()
        case .stop: stop()
        }
    }

    private func play() {
        guard !isMoving, loop != nil, !dropsLoop else { return }
        // What failed at the last lock may work at this one.
        (isBroken, failures, losses) = (false, 0, 0)
        letGo?.cancel()
        letGo = nil
        state = .starting
        begin()
    }

    private func begin() {
        guard state == .starting, !flushing else { return }
        if renderer.requiresFlushToResumeDecoding || renderer.status == .failed { return mend() }
        guard open() else { return }
        state = .moving
        Log.line("\(name): play from \(position.seconds.short)s, rate \(rate.short)")
        head(for: 1)
        feed()
        uncover()
        changed()
    }

    private func runOut() {
        guard isMoving else { return }
        guard state == .moving else { return hold() }
        state = .runningOut
        Log.line("\(name): run out from \(position.seconds.short)s, rate \(rate.short)")
        head(for: 0)
        changed()
    }

    private func stop() {
        guard state != .holding else { return }
        hold()
    }

    private func hold() {
        cut()
        waitForReading()
        state = .holding
        if dropsLoop { use(nil) }
        renderer.stopRequestingMediaData()
        Log.line("\(name): hold at \(position.seconds.short)s")
        count()
        let item = DispatchWorkItem { [weak self] in self?.release() }
        letGo = item
        queue.asyncAfter(deadline: .now() + Self.patience, execute: item)
        changed()
    }

    private func cut() {
        beat?.cancel()
        beat = nil
        ramp = nil
        CMTimebaseSetRate(timebase, rate: 0)
    }

    private func head(for target: Double) {
        ramp = Ramp(to: target, from: rate, at: CACurrentMediaTime())
        beat?.cancel()
        let beat = DispatchSource.makeTimerSource(flags: .strict, queue: queue)
        beat.schedule(deadline: .now(), repeating: 1.0 / 60, leeway: .milliseconds(2))
        beat.setEventHandler { [weak self] in self?.step() }
        self.beat = beat
        beat.resume()
    }

    private func step() {
        guard let ramp else { return }
        let now = CACurrentMediaTime()
        CMTimebaseSetRate(timebase, rate: ramp.rate(at: now))
        guard ramp.isDone(at: now) else { return }
        beat?.cancel()
        beat = nil
        self.ramp = nil
        if state == .runningOut { hold() }
    }

    /// Whether it ran smoothly can only be seen on the lock screen, so the log says it.
    private func count() {
        renderer.loadVideoPerformanceMetrics { [name] metrics in
            guard let metrics else { return }
            let (all, dropped) = (metrics.totalNumberOfFrames, metrics.numberOfDroppedFrames)
            Log.line("\(name): \(all) frames so far, \(dropped) dropped, \(metrics.numberOfCorruptedFrames) broken")
        }
    }

    // MARK: Reading

    /// Opens a reader at the very time that is up, unless there is one.
    private func open() -> Bool {
        guard reader == nil else { return true }
        guard let loop else { return false }
        let now = CMTimebaseGetTime(timebase)
        let position = position
        do {
            reader = try loop.reader(from: position)
            clock = LoopClock(now: now, position: position)
            return true
        } catch {
            fail(error)
            return false
        }
    }

    private func close() {
        renderer.stopRequestingMediaData()
        reader?.cancel()
        reader = nil
        letGo?.cancel()
        letGo = nil
    }

    private func feed() {
        renderer.requestMediaDataWhenReady(on: queue) { [weak self] in self?.pour() }
    }

    private func pour() {
        guard state == .moving || state == .runningOut, !flushing else { return renderer.stopRequestingMediaData() }
        do {
            while renderer.isReadyForMoreMediaData {
                waitForReading()
                guard let reader, var clock else { return renderer.stopRequestingMediaData() }
                if let sample = try reader.next(on: clock) {
                    if !sample.isPreroll {
                        let length = sample.duration.isNumeric ? sample.duration : CMTime(value: 1, timescale: 60)
                        clock.handed(until: sample.presentationTimeStamp + length)
                        failures = 0
                    }
                    self.clock = clock
                    renderer.enqueue(sample)
                } else {
                    try turn(clock)
                }
            }
        } catch {
            close()
            fail(error)
        }
    }

    /// Time went on, but nobody took frames or the process stood still. What is up is the last frame that was read, so it goes on
    /// from there: reading every missed turn would show them all in a rush, for minutes, and leaving them out would be a jump.
    private func waitForReading() {
        guard let clock, CMTimebaseGetTime(timebase) - clock.end > Self.lead else { return }
        Log.line("\(name): waited at \(clock.end.seconds.short)s, time was at \(CMTimebaseGetTime(timebase).seconds.short)s")
        CMTimebaseSetTime(timebase, time: clock.end)
    }

    /// The end of the file: on from its first frame, right behind the last one.
    private func turn(_ clock: LoopClock) throws {
        failures += 1
        guard failures < 3, let loop else { throw PictureError(description: "nothing to read in it") }
        let next = try loop.reader(from: .zero)
        reader?.cancel()
        reader = next
        var clock = clock
        clock.nextTurn(now: CMTimebaseGetTime(timebase))
        self.clock = clock
    }

    /// Lets the reader and everything read ahead go. The frame that is up stays.
    private func release() {
        letGo = nil
        guard state == .holding, reader != nil else { return }
        close()
        Log.line("\(name): let go at \(position.seconds.short)s")
        flush()
    }

    private func cleared() {
        clearing = false
        guard stillWaits, let still else { return }
        stillWaits = false
        try? show(still)
    }

    /// The film covers the still as soon as it has a frame, which is the same picture.
    /// Until then the still is what is up, for as long as it takes.
    private func uncover(tries: Int = 0) {
        looking?.cancel()
        looking = nil
        guard film.opacity == 0, state != .holding else { return }
        guard film.isReadyForDisplay else {
            if tries == 120 { Log.line("\(name): no first frame after a second") }
            let look = DispatchWorkItem { [weak self] in self?.uncover(tries: tries + 1) }
            looking = look
            queue.asyncAfter(deadline: .now() + (tries < 120 ? 0.008 : 0.1), execute: look)
            return
        }
        hasMoved = true
        Stage.commit { self.film.opacity = 1 }
    }

    // MARK: When it breaks

    private func mendIfNeeded() {
        guard state != .holding, !flushing, renderer.status == .failed || renderer.requiresFlushToResumeDecoding else { return }
        mend()
    }

    /// The decoder was taken away (another user, a reset). A flush brings it back, and reading starts at the frame that is up.
    func mend() {
        waitForReading()
        let now = CACurrentMediaTime()
        losses = now - lastLoss < 5 ? losses + 1 : 1
        lastLoss = now
        let error = renderer.error.map(\.logged) ?? "flush needed"
        Log.line("\(name): decoder lost at \(position.seconds.short)s, \(error)")
        guard losses < 4 else { return fail(PictureError(description: "the decoder doesn't come back")) }
        close()
        flush()
    }

    private func flush(removingImage: Bool = false) {
        guard !flushing else {
            // Asked for while another one runs: it follows, or the next loop here would start with this one's frame.
            wipes = wipes || removingImage
            return
        }
        flushing = true
        // Two flushes at a time break the renderer, and whatever is handed over before it is done is lost.
        renderer.flush(removingDisplayedImage: removingImage) { [weak self] in
            self?.queue.async { self?.flushed() }
        }
    }

    private func flushed() {
        flushing = false
        if wipes {
            wipes = false
            return flush(removingImage: true)
        }
        switch state {
        case .holding: break
        case .starting: begin()
        case .moving, .runningOut:
            guard open() else { return }
            feed()
        }
    }

    private func fail(_ error: Error) {
        Log.line("\(name): loop failed, \(loop?.path ?? "none"), \(error.logged)")
        cut()
        close()
        state = .holding
        // One that was on its way out anyway is no problem of the scene's.
        if dropsLoop { use(nil) } else { isBroken = true }
        changed()
    }

    // MARK: What is up

    /// The frame on screen, if the layer gives it. Of a loop it is the whole frame, whatever part of it is seen.
    func displayed() -> CVPixelBuffer? {
        guard hasMoved else { return still }
        return renderer.displayedPixelBuffer().map { $0 as CVPixelBuffer }
    }

    /// Otherwise the layer paints black until its first frame, and video goes to an overlay the agent can't show.
    private static func keepOutOfOverlays(_ layer: CALayer) {
        let selector = NSSelectorFromString("_setDisallowsVideoLayerDisplayCompositing:")
        guard layer.responds(to: selector), let method = class_getMethodImplementation(type(of: layer), selector) else { return }
        typealias Set = @convention(c) (AnyObject, Selector, ObjCBool) -> Void
        unsafeBitCast(method, to: Set.self)(layer, selector, true)
    }
}

extension Double {
    var short: String { String(format: "%.2f", self) }
}
