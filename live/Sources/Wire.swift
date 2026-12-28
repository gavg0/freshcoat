// Parts follow LiveWall and Phosphene, see ../NOTICE.md.
import Foundation
import IOSurface

/// Makes and reads the private objects that travel between the agent and the extension.
enum Wire {
    static let framework = "/System/Library/PrivateFrameworks/WallpaperExtensionKit.framework/WallpaperExtensionKit"

    static let classes = [
        "WallpaperIDXPC", "WallpaperCreationRequestXPC", "WallpaperUpdateRequestXPC", "WallpaperRemoteContextXPC", "WallpaperSnapshotXPC",
        "WallpaperContentTypeSetXPC", "WallpaperSettingsViewModelsXPC", "WallpaperChoiceIDXPC", "WallpaperChoiceIDsXPC",
        "WallpaperExtensionChoiceRequestXPC", "WallpaperChoiceRequestAdditionResultXPC", "WallpaperMigrationVersionXPC",
        "WallpaperDebugRequestXPC", "WallpaperDebugResponseXPC", "AuditTokenXPC",
    ]
    /// Without these there is no wallpaper.
    static let needed = ["WallpaperIDXPC", "WallpaperCreationRequestXPC", "WallpaperUpdateRequestXPC", "WallpaperRemoteContextXPC"]

    /// The classes that are missing on this macOS. Asking for it is what loads the framework, and nothing can be allowed in before.
    static let missing: [String] = {
        guard dlopen(framework, RTLD_NOW) != nil else {
            Log.line("framework: not loaded, \(dlerror().map { String(cString: $0) } ?? "no reason")")
            return classes
        }
        return classes.filter { objc_getClass($0) == nil }
    }()

    /// The framework's own protocol. Ours has the same name without the module.
    static func own(_ name: String) -> Protocol? {
        missing.count < classes.count ? objc_getProtocol("WallpaperExtensionKit.\(name)") : nil
    }

    /// The types of a method all the way into its blocks, without the names of classes and places on the stack.
    static func types(of selector: Selector, in owner: Protocol) -> String? {
        typealias Types = @convention(c) (Protocol, Selector, Bool, Bool) -> UnsafePointer<CChar>?
        guard let symbol = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "_protocol_getMethodTypeEncoding"),
            let types = unsafeBitCast(symbol, to: Types.self)(owner, selector, true, true)
        else { return nil }
        return String(cString: types).replacingOccurrences(of: "\"[^\"]*\"|[0-9]+", with: "", options: .regularExpression)
    }

    /// Whether this macOS wants a bool where 27 wants a number.
    static let isOlder: Bool = {
        guard let real = own("WallpaperExtensionXPCProtocol") else { return false }
        let shape = types(of: NSSelectorFromString("isChoiceDownloadedWith:reply:"), in: real) ?? ""
        return shape.contains("<v@?B@>") || shape.contains("<v@?c@>")
    }()

    // MARK: Making

    /// An object of a private class, decoded from an archive that says what it holds. What doesn't fit is an error, not a crash.
    static func decode(_ name: String, _ write: @escaping (NSKeyedArchiver) throws -> Void) throws -> AnyObject {
        guard let real = objc_getClass(name) as? AnyClass else { throw PictureError(description: "no class \(name)") }
        let archiver = NSKeyedArchiver(requiringSecureCoding: true)
        let standIn = StandIn(write)
        archiver.encode(standIn, forKey: NSKeyedArchiveRootObjectKey)
        archiver.finishEncoding()
        if let error = standIn.error ?? archiver.error { throw error }
        let unarchiver = try NSKeyedUnarchiver(forReadingFrom: archiver.encodedData)
        unarchiver.decodingFailurePolicy = .setErrorAndReturn
        unarchiver.setClass(real, forClassName: NSStringFromClass(StandIn.self))
        let object = unarchiver.decodeObject(of: [real], forKey: NSKeyedArchiveRootObjectKey)
        if let error = unarchiver.error { throw error }
        guard let object else { throw PictureError(description: "\(name) came out empty") }
        return object as AnyObject
    }

    @objc(FreshcoatStandIn)
    private final class StandIn: NSObject, NSSecureCoding {
        static let supportsSecureCoding = true
        let write: (NSKeyedArchiver) throws -> Void
        var error: Error?

        init(_ write: @escaping (NSKeyedArchiver) throws -> Void) { self.write = write }
        required init?(coder: NSCoder) { nil }

        func encode(with coder: NSCoder) {
            guard let archiver = coder as? NSKeyedArchiver else { return }
            do { try write(archiver) } catch { self.error = error }
        }
    }

    static func remoteContext(_ id: UInt32) throws -> AnyObject {
        do {
            let object = try decode("WallpaperRemoteContextXPC") { try $0.encodeEncodable(id, forKey: "UInt32") }
            if contextID(in: object) == id { return object }
            Log.line("remote context: the archive came out as \(contextID(in: object).map(String.init) ?? "nothing")")
        } catch {
            Log.line("remote context: not from an archive, \(error.logged)")
        }
        let object = try blank("WallpaperRemoteContextXPC", variable: "box", length: MemoryLayout<UInt32>.size)
        object.at.storeBytes(of: id, as: UInt32.self)
        return object.object
    }

    /// This class doesn't write itself into an archive, so the surface goes where the class keeps it.
    static func snapshot(_ surface: IOSurface) throws -> AnyObject {
        let object = try blank("WallpaperSnapshotXPC", variable: "rawValue", length: MemoryLayout<UnsafeRawPointer>.size)
        object.at.storeBytes(of: Unmanaged.passRetained(surface).toOpaque(), as: UnsafeRawPointer.self)
        return object.object
    }

    /// An empty object and the place of its only variable. Anything that isn't exactly as known is refused.
    private static func blank(_ name: String, variable: String, length: Int) throws -> (object: AnyObject, at: UnsafeMutableRawPointer) {
        guard let real = objc_getClass(name) as? AnyClass else { throw PictureError(description: "no class \(name)") }
        let size = class_getInstanceSize(real)
        guard let known = class_getInstanceVariable(real, variable), ivar_getOffset(known) == 8, size == 16, 8 + length <= size,
            let object = class_createInstance(real, 0)
        else { throw PictureError(description: "\(name) looks different, \(size) bytes") }
        return (object as AnyObject, Unmanaged.passUnretained(object as AnyObject).toOpaque() + 8)
    }

    // MARK: Reading

    static func contextID(in object: Any) -> UInt32? { find(in: object) { _, value in value as? UInt32 } }
    static func surface(in object: Any) -> IOSurface? {
        find(in: object) { _, value in
            let value = value as AnyObject
            return CFGetTypeID(value) == IOSurfaceGetTypeID() ? unsafeBitCast(value, to: IOSurface.self) : nil
        }
    }

    static func id(in object: Any?) -> UUID? { object.flatMap { find(in: $0) { _, value in value as? UUID } } }

    struct Request: CustomStringConvertible {
        var display: UInt32?
        var size: CGSize?
        var scale: CGFloat?
        var preview: Bool?
        var presentation: Presentation?
        var suspended: Bool?

        init(_ object: Any?) {
            guard let object else { return }
            if let destination = find("destination", in: object) {
                display = find("directDisplayID", in: destination).flatMap { find(in: $0) { _, value in value as? UInt32 } }
                size = (find("size", in: destination) as? CGSize).flatMap { $0.width > 0 && $0.height > 0 ? $0 : nil }
                scale = (find("scaleFactor", in: destination) as? CGFloat).flatMap { $0 > 0 ? $0 : nil }
            }
            preview = find("isPreview", in: object) as? Bool
            presentation = find("presentationMode", in: object).map { Presentation(name(of: $0)) }
            suspended = find("activityState", in: object).map { name(of: $0).lowercased().contains("suspend") }
        }

        var description: String {
            let place = size.map { "\(Int($0.width))x\(Int($0.height))@\(scale.map { Double($0).short } ?? "?")" } ?? "no size"
            return "\(presentation?.description ?? "no mode") \(suspended.map { $0 ? "suspended" : "active" } ?? "no activity"), "
                + "display \(display.map(String.init) ?? "none") \(place)\(preview == true ? ", preview" : "")"
        }
    }

    /// `.locked` and `.suspended(reason)` by their names.
    private static func name(of value: Any) -> String {
        let mirror = Mirror(reflecting: value)
        if mirror.displayStyle == .enum, let label = mirror.children.first?.label { return label }
        return String(describing: value)
    }

    /// Reflection hands out an optional as a value of its own, and an empty one as something that is there.
    private static func unwrapped(_ value: Any) -> Any? {
        let mirror = Mirror(reflecting: value)
        guard mirror.displayStyle == .optional else { return value }
        return mirror.children.first.flatMap { unwrapped($0.value) }
    }

    private static func find(_ label: String, in object: Any) -> Any? { find(in: object) { $0 == label ? unwrapped($1) : nil } }

    private static func find<Found>(in value: Any, depth: Int = 0, _ match: (String?, Any) -> Found?) -> Found? {
        if depth == 0, let found = match(nil, value) { return found }
        guard depth < 8 else { return nil }
        let children = Mirror(reflecting: value).children
        for child in children { if let found = match(child.label, child.value) { return found } }
        for child in children { if let found = find(in: child.value, depth: depth + 1, match) { return found } }
        return nil
    }
}
