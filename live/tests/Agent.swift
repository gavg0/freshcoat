import CoreGraphics
import Foundation

/// Stands in for WallpaperAgent: speaks to the extension over a real connection, with the real classes of the private framework.
final class Agent: NSObject, NSXPCListenerDelegate, WallpaperExtensionProxyXPCProtocol {
    private let listener = NSXPCListener.anonymous()
    private let engine: Engine
    private var connection: NSXPCConnection!
    private(set) var errors: [String] = []
    private(set) var pages: [Any] = []

    init(engine: Engine) {
        self.engine = engine
        super.init()
        listener.delegate = self
        listener.resume()
        connect()
    }

    func listener(_: NSXPCListener, shouldAcceptNewConnection connection: NSXPCConnection) -> Bool {
        Connection.accept(connection, engine: engine)
    }

    /// The agent closes its connection after some minutes without use and opens another one when it needs it.
    func connect() {
        connection?.invalidate()
        connection = NSXPCConnection(listenerEndpoint: listener.endpoint)
        connection.remoteObjectInterface = Connection.exported()
        connection.exportedInterface = Connection.remote()
        connection.exportedObject = self
        connection.resume()
    }

    private var extensionProxy: any WallpaperExtensionXPCProtocol {
        connection.remoteObjectProxyWithErrorHandler { [weak self] error in
            DispatchQueue.main.async {
                self?.errors.append(error.logged)
                Check.fail("the connection: \(error.logged)")
            }
        } as! any WallpaperExtensionXPCProtocol
    }

    // MARK: Asking

    struct Surface {
        var id = UUID()
        var display: UInt32 = CGMainDisplayID()
        var size = CGSize(width: 1200, height: 750)
        var scale: CGFloat = 1
        var preview = false
    }

    /// Nil when nothing came within `longest`.
    private func ask<Answer>(
        _ longest: TimeInterval = 4, _ question: (any WallpaperExtensionXPCProtocol, @escaping (Answer) -> Void) -> Void
    ) -> Answer? {
        var answer: Answer?
        question(extensionProxy) { value in DispatchQueue.main.async { answer = value } }
        wait(longest) { answer != nil }
        return answer
    }

    @discardableResult
    func acquire(_ surface: Surface, _ mode: String = "default", _ activity: String = "active") throws -> (
        context: UInt32?, error: Error?, took: TimeInterval
    ) {
        let (id, request) = (try Real.id(surface.id), try Real.creation(surface, mode: mode, activity: activity))
        let began = Date()
        let answer: (Any?, Error?)? = ask { extensionSide, done in extensionSide.acquire(withId: id, request: request) { done(($0, $1)) } }
        return (answer?.0.flatMap(Wire.contextID), answer.map(\.1) ?? PictureError(description: "no answer"), -began.timeIntervalSinceNow)
    }

    func update(_ surface: Surface?, _ mode: String, _ activity: String = "active") throws {
        let id = try surface.map { try Real.id($0.id) }
        let request = try Real.update(surface ?? Surface(), mode: mode, activity: activity)
        let answer: Error?? = ask { extensionSide, done in extensionSide.update(withId: id, request: request) { done($0) } }
        Check.that(answer != nil, "update to \(mode) isn't answered")
        Check.that(answer.flatMap { $0 } == nil, "update to \(mode): \(String(describing: answer))")
    }

    func invalidate(_ surface: Surface) throws {
        let id = try Real.id(surface.id)
        let answer: Error?? = ask { extensionSide, done in extensionSide.invalidate(withId: id) { done($0) } }
        Check.that(answer != nil, "invalidate isn't answered")
    }

    func snapshot(_ surface: Surface) throws -> IOSurface? {
        let id = try Real.id(surface.id)
        let answer: (Any?, Error?)? = ask { extensionSide, done in extensionSide.snapshot(withId: id) { done(($0, $1)) } }
        return answer?.0.flatMap(Wire.surface)
    }

    func settings() -> Any? {
        let answer: (Any?, Error?)? = ask { extensionSide, done in
            extensionSide.provideSettingsViewModels(withContentTypes: nil) { done(($0, $1)) }
        }
        return answer?.0
    }

    /// The messages that only want a yes.
    func smallTalk() -> [String] {
        var unanswered: [String] = []
        let nod = { (name: String, call: (any WallpaperExtensionXPCProtocol, @escaping (Error?) -> Void) -> Void) in
            let answer: Error?? = self.ask(2) { call($0, $1) }
            if answer == nil { unanswered.append(name) }
        }
        nod("selectedChoicesDidChange") { $0.selectedChoicesDidChange(for: nil, reply: $1) }
        nod("restoreSelectedChoices") { $0.restoreSelectedChoices(for: nil, reply: $1) }
        nod("handleNotification") { $0.handleNotification(withNamed: "SignificantTimeChangeNotification", reply: $1) }
        nod("removeChoiceRequest") { $0.removeChoiceRequest(withChoiceRequest: nil, reply: $1) }
        nod("addChoiceRequest") { side, done in side.addChoiceRequest(withChoiceRequest: nil, onBehalfOfProcess: nil) { done($1) } }
        nod("migrateSelectedChoice") { side, done in side.migrateSelectedChoice(for: nil) { done($1) } }
        nod("migrate") { $0.migrate(from: nil, to: nil, reply: $1) }
        nod("skip") { $0.skipShuffledContent(withId: nil, reply: $1) }
        nod("canSkip") { side, done in side.canSkipShuffledContent(withId: nil) { done($1) } }
        nod("isChoiceDownloaded") { side, done in
            side.isChoiceDownloaded(with: nil) { yes, error in done(yes == true ? error : PictureError(description: "no")) }
        }
        nod("download") { _ = $0.download(withChoiceID: nil, reply: $1) }
        nod("debug") { side, done in side.handleDebugRequest(for: nil) { done($1) } }
        nod("menu") { $0.invokeContextMenuAction(withMenuItemID: "a", groupItemID: "b", reply: $1) }
        return unanswered
    }

    // MARK: Being told

    func ping(withId _: Any?) {}
    func updateSettingsViewModels(_ models: Any?, reply: @escaping ((any Error)?) -> Void) {
        DispatchQueue.main.async { if let models { self.pages.append(models) } }
        reply(nil)
    }

    func requestReadOnlyAccess(to _: Any?, reply: @escaping (Any?, (any Error)?) -> Void) { reply(nil, nil) }
    func invalidateSnapshots(reply: @escaping ((any Error)?) -> Void) { reply(nil) }
}

/// The agent's own objects, made by the framework's own decoders.
enum Real {
    private struct Case: Encodable {
        struct Key: CodingKey {
            var stringValue: String
            var intValue: Int? { nil }
            init(stringValue: String) { self.stringValue = stringValue }
            init?(intValue _: Int) { nil }
        }

        let name: String
        func encode(to encoder: any Encoder) throws {
            var container = encoder.container(keyedBy: Key.self)
            _ = container.nestedContainer(keyedBy: Key.self, forKey: Key(stringValue: name))
        }
    }

    private struct Destination: Encodable {
        var size: CGSize
        var scaleFactor: CGFloat
        var directDisplayID: UInt32
        var colorSpace: Data

        init(_ surface: Agent.Surface) throws {
            (size, scaleFactor, directDisplayID) = (surface.size, surface.scale, surface.display)
            colorSpace = try PropertyListSerialization.data(
                fromPropertyList: CGColorSpace(name: CGColorSpace.sRGB)!.copyPropertyList()!, format: .binary, options: 0)
        }
    }

    private struct Creation: Encodable {
        var destination: Destination
        var presentationMode: Case
        var activityState: Case
        var systemAppearance = Case(name: "light")
        var isPreview: Bool
        var debugBackgrounds = false
        var configuration = Data("freshcoat".utf8)
    }

    private struct Update: Encodable {
        var destination: Destination
        var presentationMode: Case
        var activityState: Case
        var systemAppearance = Case(name: "light")
        var debugBackgrounds = false
    }

    private struct ID: Encodable { var id: UUID }

    static func id(_ id: UUID) throws -> AnyObject {
        try Wire.decode("WallpaperIDXPC") { try $0.encodeEncodable(ID(id: id), forKey: "WallpaperID") }
    }

    static func choice() throws -> AnyObject {
        let choice = SettingsPage.page(thumbnail: nil).desktop.groups[0].items[0].id
        return try Wire.decode("WallpaperChoiceIDXPC") { try $0.encodeEncodable(choice, forKey: "ID") }
    }

    static func creation(_ surface: Agent.Surface, mode: String, activity: String) throws -> AnyObject {
        let request = Creation(
            destination: try Destination(surface), presentationMode: Case(name: mode), activityState: Case(name: activity),
            isPreview: surface.preview
        )
        return try Wire.decode("WallpaperCreationRequestXPC") {
            $0.encode([] as NSArray, forKey: "files")
            try $0.encodeEncodable(request, forKey: "codable")
        }
    }

    static func update(_ surface: Agent.Surface, mode: String, activity: String) throws -> AnyObject {
        let request = Update(destination: try Destination(surface), presentationMode: Case(name: mode), activityState: Case(name: activity))
        return try Wire.decode("WallpaperUpdateRequestXPC") { try $0.encodeEncodable(request, forKey: "WallpaperUpdateRequest") }
    }
}
