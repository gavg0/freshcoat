import AppKit
import AVFoundation

@_silgen_name("CGWindowListCreateImage")
private func windowImage(_ bounds: CGRect, _ list: UInt32, _ window: UInt32, _ options: UInt32) -> Unmanaged<CGImage>?

/// Hosts a context the way the agent does, in a small window behind everything, and reads back what WindowServer makes of it.
final class Host {
    static let size = CGSize(width: 480, height: 300)
    private let window: NSWindow

    init(context: UInt32, content: CGSize) {
        window = NSWindow(contentRect: CGRect(origin: .zero, size: Self.size), styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        // Below the desktop picture: nobody sees it, and it is in nobody's way.
        window.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.minimumWindow)) + 1)
        window.ignoresMouseEvents = true
        window.collectionBehavior = [.canJoinAllSpaces, .stationary, .ignoresCycle]
        window.hasShadow = false
        window.animationBehavior = .none
        // What isn't covered shows up as magenta.
        window.backgroundColor = NSColor(srgbRed: 1, green: 0, blue: 1, alpha: 1)
        window.colorSpace = .sRGB
        let view = NSView(frame: CGRect(origin: .zero, size: Self.size))
        view.wantsLayer = true
        window.contentView = view
        let host = (NSClassFromString("CALayerHost") as! CALayer.Type).init()
        host.setValue(NSNumber(value: context), forKey: "contextId")
        host.anchorPoint = .zero
        host.bounds = CGRect(origin: .zero, size: content)
        host.position = .zero
        host.setAffineTransform(CGAffineTransform(scaleX: Self.size.width / content.width, y: Self.size.height / content.height))
        view.layer?.addSublayer(host)
        window.orderBack(nil)
        CATransaction.flush()
    }

    func close() { window.close() }

    func shot() -> Shot? {
        // This window only, without its frame.
        guard let image = windowImage(.null, 1 << 3, UInt32(window.windowNumber), 1 << 0)?.takeRetainedValue() else { return nil }
        return Shot(image)
    }

    /// One picture after the other for so long, with the time of each.
    func film(_ length: TimeInterval) -> [(time: TimeInterval, shot: Shot)] {
        var shots: [(TimeInterval, Shot)] = []
        let began = Date()
        Pace.shared?.start()
        while -began.timeIntervalSinceNow < length {
            let time = -began.timeIntervalSinceNow
            if let shot = shot() { shots.append((time, shot)) }
            Pace.shared?.look()
            wait(0.02)
        }
        return shots
    }
}

/// A plain video next to the tests, with nothing of Freshcoat's in it. macOS shows hidden windows at one frame a second at times,
/// and what this one doesn't manage either isn't Freshcoat's doing.
final class Pace {
    static var shared: Pace?
    private(set) var longest: TimeInterval = 0
    var isSlow: Bool { longest > 0.2 }

    private let window: NSWindow
    private let player: AVQueuePlayer
    private let looper: AVPlayerLooper
    private let layer = AVPlayerLayer()
    private var last: (surface: IOSurfaceID, time: CFTimeInterval) = (0, 0)

    init(_ file: String) {
        window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 48, height: 30), styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.minimumWindow)) + 1)
        window.ignoresMouseEvents = true
        player = AVQueuePlayer()
        player.preventsDisplaySleepDuringVideoPlayback = false
        looper = AVPlayerLooper(player: player, templateItem: AVPlayerItem(url: URL(fileURLWithPath: file)))
        layer.player = player
        layer.frame = CGRect(x: 0, y: 0, width: 48, height: 30)
        let view = NSView(frame: layer.frame)
        view.wantsLayer = true
        view.layer?.addSublayer(layer)
        window.contentView = view
        window.orderBack(nil)
        player.play()
    }

    func start() { (longest, last.time) = (0, CACurrentMediaTime()) }

    func look() {
        let now = CACurrentMediaTime()
        let surface = layer.displayedPixelBuffer().flatMap { CVPixelBufferGetIOSurface($0)?.takeUnretainedValue() }.map(IOSurfaceGetID) ?? 0
        if surface != last.surface { last = (surface, now) }
        longest = max(longest, now - last.time)
    }
}

struct Shot {
    static let (width, height) = (480, 300)
    let pixels: [UInt8]

    init(_ image: CGImage) {
        var pixels = [UInt8](repeating: 0, count: Self.width * Self.height * 4)
        pixels.withUnsafeMutableBytes { bytes in
            let context = CGContext(
                data: bytes.baseAddress, width: Self.width, height: Self.height, bitsPerComponent: 8, bytesPerRow: Self.width * 4,
                space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
            )!
            context.interpolationQuality = .medium
            context.draw(image, in: CGRect(x: 0, y: 0, width: Self.width, height: Self.height))
        }
        self.pixels = pixels
    }

    init?(file: String) {
        guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: file) as CFURL, nil),
            let image = CGImageSourceCreateImageAtIndex(source, 0, nil)
        else { return nil }
        self.init(image)
    }

    init?(_ surface: IOSurface) {
        surface.lock(options: .readOnly, seed: nil)
        defer { surface.unlock(options: .readOnly, seed: nil) }
        guard
            let context = CGContext(
                data: surface.baseAddress, width: surface.width, height: surface.height, bitsPerComponent: 8,
                bytesPerRow: surface.bytesPerRow,
                space: CGColorSpace(name: CGColorSpace.sRGB)!,
                bitmapInfo: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
            ), let image = context.makeImage()
        else { return nil }
        self.init(image)
    }

    func color(_ x: Double, _ y: Double) -> (Int, Int, Int) {
        let at = (Int(y * Double(Self.height)) * Self.width + Int(x * Double(Self.width))) * 4
        return (Int(pixels[at]), Int(pixels[at + 1]), Int(pixels[at + 2]))
    }

    /// Mean and largest difference of a channel, below the strip the bar walks in unless `whole`.
    func difference(_ other: Shot, whole: Bool = true) -> (mean: Double, most: Int) {
        let from = whole ? 0 : Int(Double(Self.height) * 0.34) * Self.width * 4
        var (sum, most, count) = (0, 0, 0)
        for at in stride(from: from, to: pixels.count, by: 1) where at % 4 != 3 {
            let step = abs(Int(pixels[at]) - Int(other.pixels[at]))
            sum += step
            most = max(most, step)
            count += 1
        }
        return (Double(sum) / Double(count), most)
    }

    /// Where the bar is, 0..<1: the share of the loop that is up.
    var share: Double? {
        let row = Int(Double(Self.height) * 0.15) * Self.width * 4
        let white = (0..<Self.width).filter { x in (0..<3).allSatisfy { pixels[row + x * 4 + $0] > 200 } }
        guard let first = white.first, white.count > 4 else { return nil }
        return Double(first) / Double(Self.width)
    }

    /// Any spot darker than the darkest tone of the test pictures, or the window's own magenta.
    var hole: String? {
        for y in stride(from: 0.04, to: 1, by: 0.08) {
            for x in stride(from: 0.02, to: 1, by: 0.04) {
                let (red, green, blue) = color(x, y)
                if red + green + blue < 40 { return "black at \(x.short) \(y.short)" }
                if red > 200, blue > 200, green < 80 { return "uncovered at \(x.short) \(y.short)" }
            }
        }
        return nil
    }

    func save(_ name: String) {
        var copy = pixels
        let image = copy.withUnsafeMutableBytes { bytes in
            CGContext(
                data: bytes.baseAddress, width: Self.width, height: Self.height, bitsPerComponent: 8, bytesPerRow: Self.width * 4,
                space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
            )?.makeImage()
        }
        let file = Videos.folder.deletingLastPathComponent().appendingPathComponent("\(name).png")
        guard let image, let target = CGImageDestinationCreateWithURL(file as CFURL, "public.png" as CFString, 1, nil) else { return }
        CGImageDestinationAddImage(target, image, nil)
        CGImageDestinationFinalize(target)
    }
}
