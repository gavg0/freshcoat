import AppKit
import Foundation
import IOSurface
import Metal

/// The private framework as this macOS has it.
enum FrameworkTests {
    static func run() {
        Check.group("framework, classes") {
            Check.same(Wire.missing, [], "missing classes")
        }
        Check.group("framework, methods", methods)
        Check.group("framework, the shape of macOS 26", older)
        Check.group("framework, making what is sent", objects)
        Check.group("framework, reading what comes", requests)
        Check.group("framework, over a real connection", trip)
        Check.group("framework, settings page", settings)
        Check.group("framework, who may connect", caller)
        Check.group("framework, no lock of Metal's", metal)
    }

    /// Every method of the real protocols is one of ours, with the same types all the way into the reply block.
    private static func methods() {
        let ours: [String: [Protocol]] = [
            "WallpaperExtensionXPCProtocol": [
                Wire.isOlder ? FreshcoatOlderAgentCalls.self as Protocol : WallpaperExtensionXPCProtocol.self, FreshcoatAgentCalls.self,
            ],
            "WallpaperExtensionProxyXPCProtocol": [WallpaperExtensionProxyXPCProtocol.self],
        ]
        for (name, own) in ours {
            guard let real = Wire.own(name) else { return Check.fail("\(name) isn't there") }
            let wanted = selectors(real)
            let known = own.flatMap { proto in selectors(proto).map { ($0, proto) } }
            Check.that(!wanted.isEmpty, "\(name) is empty")
            for selector in wanted {
                guard let proto = known.first(where: { $0.0 == selector })?.1 else {
                    Check.fail("\(name): \(selector) is new, \(Wire.types(of: selector, in: real) ?? "?")")
                    continue
                }
                Check.same(Wire.types(of: selector, in: proto), Wire.types(of: selector, in: real), "\(selector)")
            }
            for (selector, _) in known where !wanted.contains(selector) { Check.fail("\(name): \(selector) isn't there any more") }
            print("     \(name): \(wanted.count) methods\(Wire.isOlder ? ", the older shape" : "")")
        }
    }

    private static func selectors(_ proto: Protocol) -> [Selector] {
        var count: UInt32 = 0
        guard let list = protocol_copyMethodDescriptionList(proto, true, true, &count) else { return [] }
        defer { free(list) }
        return (0..<Int(count)).compactMap { list[$0].name }
    }

    /// On 26 the agent expects a bool from the one method 27 has changed. NSXPC compares both sides, so it is tried over a connection.
    private static func older() throws {
        final class Side: NSObject, NSXPCListenerDelegate {
            func listener(_: NSXPCListener, shouldAcceptNewConnection connection: NSXPCConnection) -> Bool {
                connection.exportedInterface = Connection.exported(older: true)
                connection.exportedObject = Handler(
                    engine: Engine(signals: Signals(start: { _ in }, levels: { [] }), stateName: "dev.gavg.freshcoat.live.tests.old"), pid: 0)
                connection.resume()
                return true
            }
        }
        let selector = #selector(Handler.isChoiceDownloaded(with:reply:))
        let newer = class_getMethodImplementation(Handler.self, selector)!
        Handler.answerWithBool()
        defer { method_setImplementation(class_getInstanceMethod(Handler.self, selector)!, newer) }
        let (side, listener) = (Side(), NSXPCListener.anonymous())
        listener.delegate = side
        listener.resume()
        let connection = NSXPCConnection(listenerEndpoint: listener.endpoint)
        connection.remoteObjectInterface = Connection.exported(older: true)
        connection.resume()
        defer { connection.invalidate() }
        var answers: [Bool] = []
        let choice = try Real.choice()
        let proxy =
            connection.remoteObjectProxyWithErrorHandler { error in DispatchQueue.main.async { Check.fail("\(error)") } }
            as! any FreshcoatOlderAgentCalls
        proxy.isChoiceDownloaded(with: choice) { yes, _ in DispatchQueue.main.async { answers.append(yes) } }
        proxy.canSkipShuffledContent(withId: nil) { yes, _ in DispatchQueue.main.async { answers.append(yes) } }
        wait(3) { answers.count == 2 }
        Check.same(answers.sorted { $0 && !$1 }, [true, false], "answers")
    }

    private static func objects() throws {
        let context = try Wire.remoteContext(0xCAFE)
        Check.same(NSStringFromClass(type(of: context)), "WallpaperRemoteContextXPC")
        Check.same(Wire.contextID(in: context), 0xCAFE)
        let surface = surface()
        let snapshot = try Wire.snapshot(surface)
        Check.same(Wire.surface(in: snapshot).map(IOSurfaceGetID), IOSurfaceGetID(surface), "the surface in a snapshot")
        Check.that((try? Wire.decode("NoSuchClass") { _ in }) == nil, "a class that isn't there")
        Check.that(
            (try? Wire.decode("WallpaperRemoteContextXPC") { $0.encode("x", forKey: "UInt32") }) == nil, "an archive that doesn't fit")
    }

    private static func requests() throws {
        let id = UUID()
        Check.same(Wire.id(in: try Real.id(id)), id, "the id")
        var surface = Agent.Surface(id: id, display: 5, size: CGSize(width: 2056, height: 1329), scale: 2, preview: true)
        for (mode, presentation) in [("default", Presentation.desktop), ("locked", .locked), ("idle", .idle)] {
            for activity in ["active", "suspended"] {
                let creation = Wire.Request(try Real.creation(surface, mode: mode, activity: activity))
                Check.same(creation.presentation, presentation, "mode of a creation")
                Check.same(creation.suspended, activity == "suspended", "activity of a creation")
                Check.same(creation.preview, true, "preview")
                Check.same(creation.display, 5, "display")
                Check.same(creation.size, surface.size, "size")
                Check.same(creation.scale, 2, "scale")
                let update = Wire.Request(try Real.update(surface, mode: mode, activity: activity))
                Check.same(update.presentation, presentation, "mode of an update")
                Check.same(update.suspended, activity == "suspended", "activity of an update")
                Check.same(update.display, 5, "display of an update")
                Check.same(update.size, surface.size, "size of an update")
            }
        }
        let empty = Agent.Surface(id: id, size: .zero, scale: 0)
        for request in [
            Wire.Request(try Real.creation(empty, mode: "locked", activity: "active")),
            Wire.Request(try Real.update(empty, mode: "locked", activity: "active")),
        ] { Check.that(request.size == nil && request.scale == nil, "a size of nothing, \(request)") }
        surface.preview = false
        Check.same(Wire.Request(try Real.creation(surface, mode: "default", activity: "active")).preview, false, "no preview")
        struct Halves {
            enum Mode { case locked, idle }
            enum Activity { case active, suspended(reason: Int) }
            var presentationMode: Mode?
            var activityState: Activity??
        }
        let (full, none) = (Wire.Request(Halves(presentationMode: .locked, activityState: .suspended(reason: 1))), Wire.Request(Halves()))
        Check.that(full.presentation == .locked && full.suspended == true, "optionals that say something, \(full)")
        Check.that(none.presentation == nil && none.suspended == nil, "optionals that say nothing, \(none)")
        Check.that(Wire.Request(nil).presentation == nil && Wire.Request("text").size == nil, "a request that is something else")
    }

    @objc private protocol Mirroring { func back(_ object: Any?, reply: @escaping (Any?) -> Void) }

    private final class Far: NSObject, NSXPCListenerDelegate, Mirroring {
        func back(_ object: Any?, reply: @escaping (Any?) -> Void) { reply(object) }
        func listener(_: NSXPCListener, shouldAcceptNewConnection connection: NSXPCConnection) -> Bool {
            connection.exportedInterface = interface()
            connection.exportedObject = self
            connection.resume()
            return true
        }
    }

    private static func interface() -> NSXPCInterface {
        let interface = NSXPCInterface(with: (any Mirroring).self)
        let classes = NSSet(array: Wire.classes.compactMap { objc_getClass($0) }) as! Set<AnyHashable>
        for reply in [false, true] {
            interface.setClasses(classes, for: #selector((any Mirroring).back(_:reply:)), argumentIndex: 0, ofReply: reply)
        }
        return interface
    }

    /// There and back, so everything is written and read twice.
    private static func trip() throws {
        let (far, listener) = (Far(), NSXPCListener.anonymous())
        listener.delegate = far
        listener.resume()
        let connection = NSXPCConnection(listenerEndpoint: listener.endpoint)
        connection.remoteObjectInterface = interface()
        connection.resume()
        defer { connection.invalidate() }
        let send = { (object: AnyObject) -> Any? in
            var (answer, done): (Any?, Bool) = (nil, false)
            let proxy = connection.remoteObjectProxyWithErrorHandler { error in
                DispatchQueue.main.async {
                    Check.fail("\(error)"); done = true
                }
            }
            (proxy as! any Mirroring).back(object) { back in DispatchQueue.main.async { (answer, done) = (back, true) } }
            wait(3) { done }
            return answer
        }
        Check.same(send(try Wire.remoteContext(4711)).flatMap(Wire.contextID), 4711, "the context's id")
        let surface = surface()
        let arrived = send(try Wire.snapshot(surface)).flatMap(Wire.surface)
        Check.same(arrived.map(IOSurfaceGetID), IOSurfaceGetID(surface), "the snapshot's surface")
        arrived?.lock(options: .readOnly, seed: nil)
        Check.same(arrived?.baseAddress.load(as: UInt32.self), 0xFF12_3456, "and its pixels")
        arrived?.unlock(options: .readOnly, seed: nil)
        let page = send(try SettingsPage.models(for: nil))
        Check.that(
            page.map { "\($0)" }?.contains("WallpaperSettingsViewModelsXPC") == true, "the settings page is \(String(describing: page))")
    }

    private static func surface() -> IOSurface {
        let surface = IOSurface(properties: [.width: 64, .height: 32, .bytesPerElement: 4, .pixelFormat: kCVPixelFormatType_32BGRA])!
        surface.lock(options: [], seed: nil)
        surface.baseAddress.storeBytes(of: 0xFF12_3456, as: UInt32.self)
        surface.unlock(options: [], seed: nil)
        return surface
    }

    private static func settings() throws {
        let still = try Videos.still("settings", in: Videos.folder, seed: 1, size: CGSize(width: 1200, height: 750))
        let scene = Scene(revision: 1, displays: [:], other: .init(still: still, loop: nil))
        let page = try SettingsPage.models(for: scene)
        Check.same(NSStringFromClass(type(of: page)), "WallpaperSettingsViewModelsXPC")
        var text = ""
        dump(Mirror(reflecting: page).children.first?.value as Any, to: &text)
        for word in ["dev.gavg.freshcoat.live", "freshcoat", "Freshcoat", "video", "thumbnail-", "com.apple.wallpaper.aerials"] {
            Check.that(text.contains(word), "\(word) isn't on the page")
        }
        for file in try FileManager.default.contentsOfDirectory(at: Places.documents, includingPropertiesForKeys: nil)
        where file.lastPathComponent.contains("thumbnail-") {
            Check.that(Shot(file: file.path) != nil, "\(file.lastPathComponent) isn't a whole picture")
        }
        // The choice Freshcoat writes into macOS's store has these bytes, no files and this provider.
        let known = SettingsPage.page(thumbnail: nil).desktop.groups[0].items[0].id.descriptor
        Check.same(known.configuration, Data("freshcoat".utf8))
        Check.same(known.files, [])
    }

    private static func caller() {
        Check.that(!Caller.isApple([kSecGuestAttributePid: getpid()] as CFDictionary, pid: getpid()), "this test is let in")
        let agents =
            NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.wallpaper.agent").map(\.processIdentifier)
            + NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.finder").map(\.processIdentifier)
        Check.that(!agents.isEmpty, "nothing of Apple's runs")
        for pid in agents {
            Check.that(Caller.isApple([kSecGuestAttributePid: pid] as CFDictionary, pid: pid), "Apple's \(pid) is refused")
        }
    }

    /// With the guard in place, using Metal leaves no lock behind that would have the process killed when it is suspended.
    private static func metal() throws {
        guard let device = MTLCreateSystemDefaultDevice() else { return print("     no Metal here") }
        let library = try device.makeLibrary(source: "kernel void nothing(device float *a [[buffer(0)]]) { a[0] = 1; }", options: nil)
        let state = try device.makeComputePipelineState(function: library.makeFunction(name: "nothing")!)
        Check.same(LockFiles.open(), [], "lock files this process holds")
        withExtendedLifetime(state) {}
    }
}

enum LockFiles {
    static func open() -> [String] {
        (0..<Int32(getdtablesize().clamped(to: 0...4096))).compactMap { file in
            var path = [CChar](repeating: 0, count: Int(MAXPATHLEN))
            guard fcntl(file, F_GETPATH, &path) == 0 else { return nil }
            let name = String(cString: path)
            return name.hasSuffix("lock.mdb") ? name : nil
        }
    }
}

private extension Comparable {
    func clamped(to range: ClosedRange<Self>) -> Self { min(max(self, range.lowerBound), range.upperBound) }
}
