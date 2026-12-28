import Foundation

enum Names {
    static let bundle = "dev.gavg.freshcoat.live"
    static let choice = "freshcoat"
    static let sceneChanged = "dev.gavg.freshcoat.live.scene"
    static let state = "dev.gavg.freshcoat.live.state"
}

enum Places {
    /// The real home folder. In the sandbox `NSHomeDirectory` is the container.
    private static let home: String = {
        guard let entry = getpwuid(getuid()), let folder = entry.pointee.pw_dir else { return NSHomeDirectory() }
        return String(cString: folder)
    }()

    static let scene =
        ProcessInfo.processInfo.environment["FRESHCOAT_LIVE_SCENE"]
        ?? home + "/Library/Application Support/Freshcoat/live/scene.json"

    static let documents =
        ProcessInfo.processInfo.environment["FRESHCOAT_LIVE_DOCUMENTS"].map { URL(fileURLWithPath: $0) }
        ?? URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent("Documents")
}
