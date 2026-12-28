import Foundation

/// Everything the agent can ask for.
final class Handler: NSObject, WallpaperExtensionXPCProtocol {
    private let engine: Engine
    private let pid: pid_t
    private(set) var calls = 0
    var agent: (any WallpaperExtensionProxyXPCProtocol)?

    init(engine: Engine, pid: pid_t) {
        self.engine = engine
        self.pid = pid
    }

    // MARK: Surfaces

    func acquire(withId id: Any?, request: Any?, reply: @escaping (Any?, (any Error)?) -> Void) {
        calls += 1
        guard let surface = Wire.id(in: id) else {
            Log.line("agent: acquire without an id")
            return reply(nil, PictureError(description: "no id") as NSError)
        }
        engine.acquire(surface, Wire.Request(request)) { result in
            do {
                reply(try Wire.remoteContext(result.get()), nil)
            } catch {
                Log.line("\(surface.uuidString.prefix(8)): acquire refused, \(error.logged)")
                reply(nil, error as NSError)
            }
        }
    }

    func update(withId id: Any?, request: Any?, reply: @escaping ((any Error)?) -> Void) {
        calls += 1
        engine.update(Wire.id(in: id), Wire.Request(request)) { reply(nil) }
    }

    func invalidate(withId id: Any?, reply: @escaping ((any Error)?) -> Void) {
        calls += 1
        engine.invalidate(Wire.id(in: id)) { reply(nil) }
    }

    func snapshot(withId id: Any?, reply: @escaping (Any?, (any Error)?) -> Void) {
        calls += 1
        engine.snapshot(Wire.id(in: id)) { result in
            do {
                reply(try Wire.snapshot(result.get()), nil)
            } catch {
                Log.line("snapshot: not sent, \(error.logged)")
                reply(nil, nil)
            }
        }
    }

    // MARK: Settings

    func provideSettingsViewModels(withContentTypes _: Any?, reply: @escaping (Any?, (any Error)?) -> Void) {
        heard("settings")
        engine.withScene { scene in
            SettingsPush.page(for: scene) { result in
                do {
                    reply(try result.get(), nil)
                } catch {
                    Log.line("settings: failed, \(error.logged)")
                    reply(nil, error as NSError)
                }
            }
        }
    }

    // MARK: Choices. There is one, it is always there, and nothing can be added to it.

    func addChoiceRequest(withChoiceRequest _: Any?, onBehalfOfProcess _: Any?, reply: @escaping (Any?, (any Error)?) -> Void) {
        heard("add choice")
        reply(nil, nil)
    }

    func removeChoiceRequest(withChoiceRequest _: Any?, reply: @escaping ((any Error)?) -> Void) { done("remove choice", reply) }
    func selectedChoicesDidChange(for _: Any?, reply: @escaping ((any Error)?) -> Void) { done("choices changed", reply) }
    func restoreSelectedChoices(for _: Any?, reply: @escaping ((any Error)?) -> Void) { done("choices restored", reply) }
    func invokeContextMenuAction(withMenuItemID _: Any?, groupItemID _: Any?, reply: @escaping ((any Error)?) -> Void) {
        done("menu", reply)
    }

    func isChoiceDownloaded(with _: Any?, reply: @escaping (NSNumber?, (any Error)?) -> Void) {
        heard("is it downloaded")
        reply(true, nil)
    }

    /// The same method as macOS 26 calls it.
    static func answerWithBool() {
        let selector = #selector(isChoiceDownloaded(with:reply:))
        let answer: @convention(block) (AnyObject, Any?, @convention(block) (ObjCBool, NSError?) -> Void) -> Void = { handler, _, reply in
            (handler as? Handler)?.heard("is it downloaded")
            reply(true, nil)
        }
        guard let method = class_getInstanceMethod(Handler.self, selector) else { return }
        method_setImplementation(method, imp_implementationWithBlock(answer))
    }

    func download(withChoiceID _: Any?, reply: @escaping ((any Error)?) -> Void) -> Progress? {
        done("download", reply)
        return nil
    }

    func pauseDownload(for _: Any?, reply: @escaping ((any Error)?) -> Void) { done("pause download", reply) }
    func cancelDownload(for _: Any?, reply: @escaping ((any Error)?) -> Void) { done("cancel download", reply) }
    func resumeDownload(for _: Any?, reply: @escaping ((any Error)?) -> Void) { done("resume download", reply) }
    func removeDownload(for _: Any?, reply: @escaping ((any Error)?) -> Void) { done("remove download", reply) }

    func migrateSelectedChoice(for choice: Any?, reply: @escaping (Any?, (any Error)?) -> Void) {
        heard("migrate choice")
        reply(choice, nil)
    }

    func migrate(from _: Any?, to _: Any?, reply: @escaping ((any Error)?) -> Void) { done("migrate", reply) }

    // MARK: The rest

    func skipShuffledContent(withId _: Any?, reply: @escaping ((any Error)?) -> Void) { done("skip", reply) }

    func canSkipShuffledContent(withId _: Any?, reply: @escaping (Bool, (any Error)?) -> Void) {
        calls += 1
        reply(false, nil)
    }

    func handleDebugRequest(for _: Any?, reply: @escaping (Any?, (any Error)?) -> Void) {
        heard("debug")
        reply(nil, nil)
    }

    func handleNotification(withNamed name: Any?, reply: @escaping ((any Error)?) -> Void) {
        done("notification \(name ?? "without a name")", reply)
    }

    private func heard(_ what: String) {
        calls += 1
        engine.heard(what)
    }

    private func done(_ what: String, _ reply: ((any Error)?) -> Void) {
        heard(what)
        reply(nil)
    }
}
