// Parts follow LiveWall and Phosphene, see ../NOTICE.md.
import ExtensionFoundation
import Foundation

struct LiveConfiguration: AppExtensionConfiguration {
    func accept(connection: NSXPCConnection) -> Bool {
        guard Caller.isApple(connection) else { return false }
        return Connection.accept(connection, engine: .shared)
    }
}

enum Connection {
    private static let answersWithBool: Void = Handler.answerWithBool()

    static func accept(_ connection: NSXPCConnection, engine: Engine) -> Bool {
        let handler = Handler(engine: engine, pid: connection.processIdentifier)
        if Wire.isOlder { answersWithBool }
        connection.exportedInterface = exported()
        connection.exportedObject = handler
        connection.remoteObjectInterface = remote()
        connection.interruptionHandler = { Log.line("connection: interrupted") }
        connection.invalidationHandler = { [weak handler] in
            // One that never asked for anything is how macOS gives up on an extension.
            Log.line("connection: closed, \(handler?.calls ?? 0) calls")
            if let handler { SettingsPush.forget(handler) }
        }
        handler.agent =
            connection.remoteObjectProxyWithErrorHandler { Log.line("agent: doesn't take it, \($0.logged)") }
            as? any WallpaperExtensionProxyXPCProtocol
        SettingsPush.remember(handler)
        connection.resume()
        Log.line("connection: from \(connection.processIdentifier)")
        return true
    }

    /// What the agent may call, with the classes that may come in and go out. Also what a stand-in for the agent needs.
    static func exported(older: Bool = Wire.isOlder) -> NSXPCInterface {
        let classes = allowed()
        let interface = NSXPCInterface(with: older ? (any FreshcoatOlderAgentCalls).self : (any WallpaperExtensionXPCProtocol).self)
        for (selector, takes, gives) in methods {
            for index in 0..<takes { interface.setClasses(classes, for: selector, argumentIndex: index, ofReply: false) }
            // The bool the older shape replies with is no object, and NSXPC throws when it is given classes.
            let isBool = older && selector == #selector(Handler.isChoiceDownloaded(with:reply:))
            if gives, !isBool { interface.setClasses(classes, for: selector, argumentIndex: 0, ofReply: true) }
        }
        return interface
    }

    static func remote() -> NSXPCInterface {
        let interface = NSXPCInterface(with: (any WallpaperExtensionProxyXPCProtocol).self)
        let update = #selector((any WallpaperExtensionProxyXPCProtocol).updateSettingsViewModels(_:reply:))
        interface.setClasses(allowed(), for: update, argumentIndex: 0, ofReply: false)
        return interface
    }

    /// Selector, number of objects it takes, whether its reply carries one.
    static let methods: [(Selector, Int, Bool)] = [
        (#selector(Handler.acquire(withId:request:reply:)), 2, true),
        (#selector(Handler.update(withId:request:reply:)), 2, false),
        (#selector(Handler.invalidate(withId:reply:)), 1, false),
        (#selector(Handler.snapshot(withId:reply:)), 1, true),
        (#selector(Handler.provideSettingsViewModels(withContentTypes:reply:)), 1, true),
        (#selector(Handler.addChoiceRequest(withChoiceRequest:onBehalfOfProcess:reply:)), 2, true),
        (#selector(Handler.removeChoiceRequest(withChoiceRequest:reply:)), 1, false),
        (#selector(Handler.selectedChoicesDidChange(for:reply:)), 1, false),
        (#selector(Handler.restoreSelectedChoices(for:reply:)), 1, false),
        (#selector(Handler.invokeContextMenuAction(withMenuItemID:groupItemID:reply:)), 2, false),
        (#selector(Handler.isChoiceDownloaded(with:reply:)), 1, true),
        (#selector(Handler.download(withChoiceID:reply:)), 1, false),
        (#selector(Handler.pauseDownload(for:reply:)), 1, false),
        (#selector(Handler.cancelDownload(for:reply:)), 1, false),
        (#selector(Handler.resumeDownload(for:reply:)), 1, false),
        (#selector(Handler.removeDownload(for:reply:)), 1, false),
        (#selector(Handler.migrateSelectedChoice(for:reply:)), 1, true),
        (#selector(Handler.migrate(from:to:reply:)), 2, false),
        (#selector(Handler.skipShuffledContent(withId:reply:)), 1, false),
        (#selector(Handler.canSkipShuffledContent(withId:reply:)), 1, false),
        (#selector(Handler.handleDebugRequest(for:reply:)), 1, true),
        (#selector(Handler.handleNotification(withNamed:reply:)), 1, false),
    ]

    private static func allowed() -> Set<AnyHashable> {
        let classes = NSMutableSet()
        for name in Wire.classes where !Wire.missing.contains(name) { if let real = objc_getClass(name) { classes.add(real) } }
        for plain in [NSString.self, NSNumber.self, NSData.self, NSArray.self, NSDictionary.self, NSURL.self, NSUUID.self, NSError.self]
            as [AnyClass]
        {
            classes.add(plain)
        }
        return classes as! Set<AnyHashable>
    }
}
