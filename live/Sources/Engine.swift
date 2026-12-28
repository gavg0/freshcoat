import AVFoundation
import ColorSync
import CoreGraphics

/// Knows every surface and the scene. All of it lives on one queue.
final class Engine {
    static let shared = Engine(signals: Signals.real)

    /// A surface that is asked for again within this time was never away.
    static let grace: TimeInterval = 5
    static let answer: TimeInterval = 2
    /// How long the session's dictionary may take to say what a notification has said already.
    static let lag: TimeInterval = 2

    let queue = DispatchQueue(label: "dev.gavg.freshcoat.live.engine", qos: .userInteractive)
    var sceneChanged: (Scene) -> Void = { _ in }

    private let signals: Signals
    private let publisher: StatePublisher
    private var stages: [UUID: Stage] = [:]
    private var endings: [UUID: DispatchWorkItem] = [:]
    private var playback = Playback()
    private var scene: Scene?
    private var sceneMark: FileMark?
    private var state: LiveState?
    private var frameworkProblem = Problem.none
    private var sceneProblem = Problem.none
    private var contextProblem = Problem.none
    private var watch: DispatchSourceTimer?
    private var settling: DispatchWorkItem?
    private var notified = -Double.infinity
    private var rereading: DispatchWorkItem?

    init(signals: Signals, stateName: String = Names.state) {
        self.signals = signals
        publisher = StatePublisher(name: stateName)
    }

    func start(missing: [String]) {
        queue.async { [self] in
            if missing.contains(where: Wire.needed.contains) { frameworkProblem = .framework }
            readScene()
            refresh()
            publish()
        }
        signals.start { [weak self] event in
            self?.queue.async { self?.take(event) }
        }
        CFNotificationCenterAddObserver(
            CFNotificationCenterGetDarwinNotifyCenter(), Unmanaged.passUnretained(self).toOpaque(),
            { _, engine, _, _, _ in
                guard let engine else { return }
                Unmanaged<Engine>.fromOpaque(engine).takeUnretainedValue().sceneWasWritten()
            }, Names.sceneChanged as CFString, nil, .deliverImmediately
        )
    }

    /// The tests look at them, on the queue.
    var surfaces: [Stage] { Array(stages.values) }

    // MARK: Scene

    private func sceneWasWritten() {
        queue.async { [self] in
            Log.line("scene: notified")
            // Posted again because nothing was acknowledged: whatever failed gets another try.
            sceneMark = nil
            readScene()
            publish(always: true)
        }
    }

    /// Anything the agent says may be the first thing heard since the process was suspended.
    private func catchUp() {
        readScene()
        refresh()
    }

    private func readScene() {
        let mark = FileMark(Places.scene)
        if mark == sceneMark, mark != nil { return }
        do {
            let new = try Scene(Data(contentsOf: URL(fileURLWithPath: Places.scene)))
            sceneMark = mark
            sceneProblem = .none
            if new != scene {
                let moving = new.displays.values.filter { $0.loop != nil }.count
                Log.line("scene: revision \(new.revision), \(new.displays.count) displays, \(moving) move")
            }
            scene = new
            for stage in stages.values { show(new, on: stage) }
            sceneChanged(new)
        } catch {
            sceneProblem = .scene
            Log.line("scene: can't be read, \(error.logged)")
        }
        publish()
    }

    private func show(_ scene: Scene, on stage: Stage) {
        let uuid = Self.uuid(of: stage.display)
        guard let picture = scene.picture(for: uuid, preview: stage.preview) else {
            return Log.line("\(stage.name): no picture for display \(stage.display) \(uuid ?? "unknown")")
        }
        stage.show(picture, revision: scene.revision)
    }

    static func uuid(of display: UInt32) -> String? {
        guard display != 0, let id = CGDisplayCreateUUIDFromDisplayID(display)?.takeRetainedValue() else { return nil }
        return (CFUUIDCreateString(nil, id) as String).uppercased()
    }

    // MARK: What the agent says

    func acquire(_ id: UUID, _ request: Wire.Request, reply: @escaping (Result<UInt32, Error>) -> Void) {
        let once = Once(reply)
        queue.async { [self] in
            let ending = endings.removeValue(forKey: id)
            ending?.cancel()
            // On an awake Mac an unknown display is still a picture: 0 shows the one for all others.
            let display = request.display ?? stages[id]?.display ?? 0
            let size = request.size ?? stages[id]?.size ?? Self.size(of: display)
            let scale = request.scale ?? stages[id]?.scale ?? 2
            let preview = request.preview ?? stages[id]?.preview ?? false
            let kind = stages[id] == nil ? "new" : ending == nil ? "again" : "back"
            Log.line("\(id.uuidString.prefix(8)): acquire \(kind) \(request) \(Self.uuid(of: display) ?? "")")
            guard let stage = stages[id] ?? Stage(id: id, display: display, preview: preview, size: size, scale: scale, queue: queue) else {
                contextProblem = .context
                Log.line("\(id.uuidString.prefix(8)): no context")
                publish()
                once(.failure(PictureError(description: "no remote context")))
                return
            }
            contextProblem = .none
            let isNew = stages[id] == nil
            stages[id] = stage
            if isNew { stage.changed = { [weak self] in self?.publish() } }
            let moved = stage.place(display: display, preview: preview, size: size, scale: scale)
            playback.take(.acquired(id, display: display, preview: preview, request.presentation, suspended: request.suspended))
            readScene()
            if let scene, isNew || moved || stage.picture == nil { show(scene, on: stage) }
            refresh()
            publish()
            let context = stage.context.contextId
            let began = CACurrentMediaTime()
            DispatchQueue.global(qos: .userInteractive).asyncAfter(deadline: .now() + Self.answer) {
                if once(.success(context)) { Log.line("\(id.uuidString.prefix(8)): answered after \(Self.answer)s without a picture") }
            }
            whenUp(stage, until: began + Self.answer) {
                let took = (CACurrentMediaTime() - began).short
                if once(.success(context)) { Log.line("\(id.uuidString.prefix(8)): up as context \(context) after \(took)s") }
            }
        }
    }

    private func whenUp(_ stage: Stage, until end: CFTimeInterval, _ then: @escaping () -> Void) {
        if stage.isUp { return then() }
        guard stages[stage.id] === stage, CACurrentMediaTime() < end else { return }
        queue.asyncAfter(deadline: .now() + 0.008) { [weak self] in self?.whenUp(stage, until: end, then) }
    }

    func update(_ id: UUID?, _ request: Wire.Request, then: @escaping () -> Void) {
        queue.async { [self] in
            defer { then() }
            let known = id.map { stages[$0] != nil } ?? true
            Log.line("\(id.map { String($0.uuidString.prefix(8)) } ?? "all"): update \(request)\(known ? "" : ", not one of ours")")
            if let id, let stage = stages[id] {
                let display = request.display ?? stage.display
                if stage.place(
                    display: display, preview: request.preview ?? stage.preview, size: request.size ?? stage.size,
                    scale: request.scale ?? stage.scale)
                {
                    playback.take(.moved(id, display: display))
                    if let scene { show(scene, on: stage) }
                }
            }
            playback.take(.updated(id, request.presentation, suspended: request.suspended))
            catchUp()
        }
    }

    func invalidate(_ id: UUID?, then: @escaping () -> Void) {
        queue.async { [self] in
            defer { then() }
            Log.line("\(id.map { String($0.uuidString.prefix(8)) } ?? "nobody"): invalidate")
            guard let id, stages[id] != nil else { return }
            playback.take(.invalidated(id))
            endings[id]?.cancel()
            let ending = DispatchWorkItem { [weak self] in self?.end(id) }
            endings[id] = ending
            queue.asyncAfter(deadline: .now() + Self.grace, execute: ending)
            catchUp()
        }
    }

    private func end(_ id: UUID) {
        endings[id] = nil
        playback.take(.removed(id))
        guard let stage = stages.removeValue(forKey: id) else { return }
        stage.tearDown()
        Log.line("\(stage.name): gone, \(stages.count) left")
        refresh()
        publish()
    }

    func snapshot(_ id: UUID?, then: @escaping (Result<IOSurface, Error>) -> Void) {
        queue.async { [self] in
            catchUp()
            let name = id.map { String($0.uuidString.prefix(8)) } ?? "nobody"
            guard let stage = id.flatMap({ stages[$0] }) ?? (stages.count == 1 ? stages.values.first : nil) else {
                Log.line("\(name): snapshot of nothing")
                return then(.failure(PictureError(description: "unknown surface")))
            }
            let source = stage.snapshotSource
            DispatchQueue.global(qos: .userInitiated).async {
                let began = CACurrentMediaTime()
                let result = Result { try Snapshot.surface(of: source) }
                switch result {
                case let .success((surface, from)):
                    Log.line(
                        "\(name): snapshot \(surface.width)x\(surface.height) from the \(from) in \((CACurrentMediaTime() - began).short)s")
                case let .failure(error):
                    Log.line("\(name): snapshot failed, \(error.logged)")
                }
                then(result.map(\.surface))
            }
        }
    }

    /// Everything else the agent sends is still a sign that something may have changed.
    func heard(_ what: String) {
        queue.async { [self] in
            Log.line("agent: \(what)")
            catchUp()
        }
    }

    func withScene(_ body: @escaping (Scene?) -> Void) {
        queue.async { [self] in
            readScene()
            body(scene)
        }
    }

    // MARK: What the Mac says

    private func take(_ event: Playback.Event) {
        if event.isOfSession {
            notified = CACurrentMediaTime()
            rereading?.cancel()
            let reread = DispatchWorkItem { [weak self] in self?.refresh() }
            rereading = reread
            queue.asyncAfter(deadline: .now() + Self.lag + 0.1, execute: reread)
        }
        note(event)
        refresh()
    }

    /// Both ways the Mac speaks end here: its notifications, and what is read from the session.
    private func note(_ event: Playback.Event) {
        let before = playback
        playback.take(event)
        if playback != before { Log.line("mac: \(event)") }
        guard playback.screenLocked != before.screenLocked else { return }
        settling?.cancel()
        settling = nil
        guard playback.screenLocked else { return }
        let settled = DispatchWorkItem { [weak self] in
            self?.playback.take(.lockSettled)
            self?.refresh()
        }
        settling = settled
        queue.asyncAfter(deadline: .now() + 0.7, execute: settled)
    }

    private func refresh() {
        let isBehind = CACurrentMediaTime() < notified + Self.lag
        for event in signals.levels() where !(isBehind && event.isOfSession) { note(event) }
        for (id, stage) in stages { stage.follow(playback.motion(of: id)) }
        watchLock()
    }

    /// While a lock screen moves, look every other second whether there still is one: nothing may go on moving on the desktop.
    private func watchLock() {
        let needed = stages.contains { playback.motion(of: $0.key) == .play && !$0.value.preview }
        if needed, watch == nil {
            let timer = DispatchSource.makeTimerSource(queue: queue)
            timer.schedule(deadline: .now() + 2, repeating: 2, leeway: .milliseconds(200))
            timer.setEventHandler { [weak self] in self?.refresh() }
            watch = timer
            timer.resume()
        } else if !needed {
            watch?.cancel()
            watch = nil
        }
    }

    private func publish(always: Bool = false) {
        var new = LiveState()
        new.revision = state?.revision ?? 0
        if let scene, !stages.isEmpty {
            let missing = stages.values.filter { $0.revision != scene.revision }
            if missing.isEmpty { new.revision = scene.revision }
            // Acknowledged by the surfaces before it, but this one can't show it.
            if new.revision == scene.revision, missing.contains(where: { $0.problem == .still }) { new.revision &-= 1 }
        }
        new.surfaces = stages.count
        new.playing = stages.values.filter(\.isMoving).count
        new.problem =
            [
                frameworkProblem, sceneProblem,
                stages.values.map(\.problem).filter { $0 != .none }.min { $0.rawValue < $1.rawValue } ?? .none, contextProblem,
            ]
            .first { $0 != .none } ?? .none
        guard always || new != state else { return }
        if new != state { Log.line("state: \(new)") }
        state = new
        publisher.publish(new)
    }

    private static func size(of display: UInt32) -> CGSize {
        let size = CGDisplayBounds(display == 0 ? CGMainDisplayID() : display).size
        return size.width > 0 ? size : CGSize(width: 1728, height: 1117)
    }
}

/// Whoever comes first answers.
final class Once<Value> {
    private let lock = NSLock()
    private var reply: ((Value) -> Void)?

    init(_ reply: @escaping (Value) -> Void) { self.reply = reply }

    @discardableResult
    func callAsFunction(_ value: Value) -> Bool {
        lock.lock()
        let reply = self.reply
        self.reply = nil
        lock.unlock()
        reply?(value)
        return reply != nil
    }
}
