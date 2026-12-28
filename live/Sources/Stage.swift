import AVFoundation
import QuartzCore

/// One surface the agent hosts: its own context, a root layer, and two pictures of which one is in front.
/// A video layer that is added after the context is hosted never shows up, so both are there from the start.
final class Stage {
    static let fade: TimeInterval = 0.6

    let id: UUID
    let name: String
    let context: CAContext
    private(set) var display: UInt32
    private(set) var preview: Bool
    private(set) var size: CGSize
    private(set) var scale: CGFloat
    /// The revision whose picture is up here.
    private(set) var revision: UInt16?
    private(set) var picture: Scene.Picture?
    var problem: Problem { stillFailed ? .still : loopFailed ? .loop : .none }
    var changed: () -> Void = {}

    private let queue: DispatchQueue
    private let root = CALayer()
    private let slots: [Slot]
    private var frontIndex = 0
    private var motion = Motion.stop
    private var loading: Scene.Picture?
    private var next: (picture: Scene.Picture, revision: UInt16)?
    private var later: LoopFile?
    /// The surface has grown past its still, which stays up until a larger one is there.
    private var outgrown = false
    /// The last still asked for couldn't be read. The one before it is still up.
    private var stillFailed = false
    private var loopFailed = false
    private var fading = false
    private var turn = 0
    private var gone = false

    var front: Slot { slots[frontIndex] }
    private var back: Slot { slots[1 - frontIndex] }
    var isMoving: Bool { slots.contains(where: \.isMoving) }
    var isUp: Bool { picture != nil && front.isReady }

    init?(id: UUID, display: UInt32, preview: Bool, size: CGSize, scale: CGFloat, queue: DispatchQueue) {
        // The display ties the context to the one that shows it, which is what paces the video.
        guard let context = CAContext.remoteContext(options: display == 0 ? nil : ["displayId": display]), context.contextId != 0 else {
            return nil
        }
        self.id = id
        self.context = context
        self.display = display
        self.preview = preview
        self.size = size
        self.scale = scale
        self.queue = queue
        name = String(id.uuidString.prefix(8))
        slots = ["a", "b"].map { [name] in Slot(name: "\(name)/\($0)", queue: queue) }
        for slot in slots {
            root.addSublayer(slot.layer)
            slot.changed = { [weak self] in self?.slotChanged() }
        }
        root.isOpaque = true
        root.masksToBounds = true
        back.layer.opacity = 0
        Self.commit {
            self.lay()
            context.layer = self.root
        }
    }

    // MARK: Where it is

    /// Whether anything about it changed.
    func place(display: UInt32, preview: Bool, size: CGSize, scale: CGFloat) -> Bool {
        guard display != self.display || preview != self.preview || size != self.size || scale != self.scale else { return false }
        let grows = size.width * scale > self.size.width * self.scale + 1 || size.height * scale > self.size.height * self.scale + 1
        (self.display, self.preview, self.size, self.scale) = (display, preview, size, scale)
        Self.commit { self.lay() }
        // The still was read just big enough for the size before.
        if grows, let picture, let revision, let still = front.still, Self.isShort(still, of: pixels) {
            outgrown = true
            show(picture, revision: revision)
        }
        return true
    }

    private var pixels: CGSize { CGSize(width: size.width * scale, height: size.height * scale) }

    private static func isShort(_ still: CVPixelBuffer, of pixels: CGSize) -> Bool {
        CGFloat(CVPixelBufferGetWidth(still)) < pixels.width * 0.97 || CGFloat(CVPixelBufferGetHeight(still)) < pixels.height * 0.97
    }

    private func lay() {
        root.frame = CGRect(origin: .zero, size: size)
        root.contentsScale = scale
        for slot in slots { slot.lay(root.bounds, scale: scale) }
    }

    // MARK: What it shows

    func show(_ picture: Scene.Picture, revision: UInt16) {
        if picture == self.picture, !outgrown {
            next = nil
            guard loading == nil else { return next = (picture, revision) }
            stillFailed = false
            acknowledge(revision)
            if loopFailed { openLoop(of: picture, in: front) }
            return
        }
        guard loading == nil, !fading else {
            next = (picture, revision)
            return
        }
        if let up = self.picture, up.still == picture.still, !outgrown {
            self.picture = picture
            stillFailed = false
            acknowledge(revision)
            return openLoop(of: picture, in: front)
        }
        load(picture, revision: revision)
    }

    private func load(_ picture: Scene.Picture, revision: UInt16) {
        loading = picture
        let pixels = pixels
        DispatchQueue.global(qos: .userInitiated).async { [queue, weak self] in
            let result = Result { try Stills.load(picture.still, filling: pixels) }
            queue.async { self?.loaded(picture, revision: revision, for: pixels, result) }
        }
    }

    private func loaded(_ picture: Scene.Picture, revision: UInt16, for asked: CGSize, _ result: Result<CVPixelBuffer, Error>) {
        guard !gone else { return }
        loading = nil
        do {
            let still = try result.get()
            let isFirst = self.picture == nil && !front.isReady
            let slot = isFirst ? front : back
            try slot.show(still)
            self.picture = picture
            later = nil
            // The surface may have grown while this was read.
            outgrown = (pixels.width > asked.width + 1 || pixels.height > asked.height + 1) && Self.isShort(still, of: pixels)
            if outgrown, next == nil { next = (picture, revision) }
            (stillFailed, loopFailed) = (false, false)
            let color = Stills.average(still)
            Self.commit { self.root.backgroundColor = color }
            Log.line(
                "\(name): still \(CVPixelBufferGetWidth(still))x\(CVPixelBufferGetHeight(still)) revision \(revision) \(picture.still)")
            openLoop(of: picture, in: slot)
            acknowledge(revision)
            if isFirst { showNext() } else { cross() }
        } catch {
            stillFailed = true
            Log.line("\(name): still failed, \(picture.still), \(error.logged)")
            changed()
            showNext()
        }
    }

    private func openLoop(of picture: Scene.Picture, in slot: Slot) {
        turn += 1
        let turn = turn
        guard let path = picture.loop else {
            slot.use(nil)
            later = nil
            loopFailed = false
            return changed()
        }
        LoopFile.open(path, crop: picture.crop) { [queue, weak self] result in
            queue.async { self?.opened(result, path: path, in: slot, turn: turn) }
        }
    }

    private func opened(_ result: Result<LoopFile, Error>, path: String, in slot: Slot, turn: Int) {
        guard !gone, turn == self.turn else { return }
        switch result {
        case let .success(loop):
            Log.line("\(name): loop \(loop.length.seconds.short)s \(path)")
            loopFailed = false
            if slot.hasMoved {
                later = loop
                if motion == .play { _ = replay() }
            } else {
                slot.use(loop)
                slot.follow(motion)
            }
        case let .failure(error):
            loopFailed = true
            Log.line("\(name): loop failed, \(path), \(error.logged)")
        }
        changed()
    }

    /// Another loop for a picture that has moved already starts from the still again, so it comes in over the frame that is up.
    private func replay() -> Bool {
        guard !fading, loading == nil, let loop = later, let still = front.still, (try? back.show(still)) != nil else { return false }
        later = nil
        back.use(loop)
        cross()
        return true
    }

    private func cross() {
        let (incoming, outgoing) = (back, front)
        frontIndex = 1 - frontIndex
        fading = true
        incoming.follow(motion)
        // The new layer has to have its first frame before it is seen.
        whenReady(incoming, tries: 60) { [weak self] in self?.fadeIn(incoming, over: outgoing) }
    }

    private func whenReady(_ slot: Slot, tries: Int, then: @escaping () -> Void) {
        guard !gone else { return }
        if slot.isReady || tries == 0 { return then() }
        queue.asyncAfter(deadline: .now() + 0.016) { [weak self] in self?.whenReady(slot, tries: tries - 1, then: then) }
    }

    private func fadeIn(_ incoming: Slot, over outgoing: Slot) {
        Self.commit {
            outgoing.layer.zPosition = 0
            incoming.layer.zPosition = 1
            incoming.layer.opacity = 1
            let fade = CABasicAnimation(keyPath: "opacity")
            fade.fromValue = 0
            fade.toValue = 1
            fade.duration = Self.fade
            fade.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
            incoming.layer.add(fade, forKey: "fade")
        }
        queue.asyncAfter(deadline: .now() + Self.fade + 0.1) { [weak self] in self?.faded(outgoing) }
    }

    private func faded(_ outgoing: Slot) {
        guard !gone else { return }
        Self.commit { outgoing.layer.opacity = 0 }
        outgoing.clear()
        fading = false
        showNext()
        changed()
    }

    private func showNext() {
        if let next {
            self.next = nil
            show(next.picture, revision: next.revision)
        }
        // A loop that came during the fade had to wait for its end.
        if motion == .play { _ = replay() }
    }

    private func acknowledge(_ revision: UInt16) {
        self.revision = revision
        changed()
    }

    // MARK: How it moves

    func follow(_ motion: Motion) {
        guard motion != self.motion else { return }
        self.motion = motion
        if motion == .play, replay() { return }
        for slot in slots { slot.follow(motion) }
    }

    private func slotChanged() {
        if front.isBroken { loopFailed = true } else if front.loop != nil { loopFailed = false }
        changed()
    }

    var snapshotSource: Snapshot.Source {
        let slot = front
        return Snapshot.Source(
            displayed: slot.displayed(), loop: slot.hasMoved ? slot.source : nil, position: slot.position, still: slot.still, pixels: pixels
        )
    }

    // MARK: Its end

    func tearDown() {
        gone = true
        for slot in slots { slot.clear() }
        // Letting go of the context isn't enough: the agent's side keeps its layers until it is invalidated.
        Self.commit { self.context.layer = nil }
        context.invalidate()
    }

    /// Off the main thread nothing commits by itself, and a context other processes show only gets what was flushed.
    static func commit(_ changes: () -> Void) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        changes()
        CATransaction.commit()
        CATransaction.flush()
    }
}
