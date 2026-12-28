import Foundation

/// Since macOS 27 Metal keeps a record of the shader archives a process uses, in a database it keeps locked until it ends.
/// A process that is suspended while it holds a file lock is killed (0xdead10cc), and the agent doesn't start it again after that.
/// A file where Metal wants a folder makes it go without the record. It has to be there before anything touches Metal.
enum MetalGuard {
    static func folders(cache: String, bundle: String) -> [String] {
        // In the sandbox the cache folder already carries the bundle's name, and Metal adds it once more.
        let own = URL(fileURLWithPath: cache).lastPathComponent == bundle
        return [cache + "/" + bundle + "/com.apple.metal"] + (own ? [cache + "/com.apple.metal"] : [])
    }

    static func install() {
        var buffer = [CChar](repeating: 0, count: Int(PATH_MAX))
        guard confstr(_CS_DARWIN_USER_CACHE_DIR, &buffer, buffer.count) > 0 else {
            Log.line("metal guard: no cache folder")
            return
        }
        let cache = URL(fileURLWithPath: String(cString: buffer)).path
        let bundle = Bundle.main.bundleIdentifier ?? Names.bundle
        for folder in folders(cache: cache, bundle: bundle) { block(folder + "/archiveUsage.db") }
    }

    static func block(_ path: String) {
        var info = stat()
        if lstat(path, &info) == 0, info.st_mode & S_IFMT == S_IFREG { return }
        let files = FileManager.default
        do {
            try files.createDirectory(atPath: (path as NSString).deletingLastPathComponent, withIntermediateDirectories: true)
            if files.fileExists(atPath: path) { try files.removeItem(atPath: path) }
            guard files.createFile(atPath: path, contents: nil, attributes: [.posixPermissions: 0o444]) else {
                throw CocoaError(.fileWriteUnknown)
            }
            Log.line("metal guard: in place at \(path)")
        } catch {
            Log.line("metal guard: failed at \(path), \(error.logged)")
        }
    }
}

extension Error {
    /// Domain and code, which is what one looks up.
    var logged: String {
        let error = self as NSError
        let below = (error.userInfo[NSUnderlyingErrorKey] as? NSError).map { " < \($0.domain) \($0.code)" } ?? ""
        return "\(error.domain) \(error.code)\(below) \(error.localizedDescription)"
    }
}
