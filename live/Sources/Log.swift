import Foundation
import os

/// One line for everything that happens: in the unified log, and in a file in the container.
enum Log {
    private static let system = Logger(subsystem: "dev.gavg.freshcoat.live", category: "extension")
    private static let file = LogFile(folder: Places.documents)

    static func line(_ text: String) {
        system.notice("\(text, privacy: .public)")
        file.write(text)
    }

    static func flush() { file.flush() }
}

/// `extension.log`, and the one before it as `extension.1.log`.
final class LogFile {
    private let queue = DispatchQueue(label: "dev.gavg.freshcoat.live.log", qos: .utility)
    private let now: URL
    private let before: URL
    private let limit: UInt64
    private var handle: FileHandle?
    private var size: UInt64 = 0
    private let clock: DateFormatter = {
        let clock = DateFormatter()
        clock.locale = Locale(identifier: "en_US_POSIX")
        clock.dateFormat = "yyyy-MM-dd HH:mm:ss.SSS"
        return clock
    }()

    init(folder: URL, limit: UInt64 = 1 << 20) {
        now = folder.appendingPathComponent("extension.log")
        before = folder.appendingPathComponent("extension.1.log")
        self.limit = limit
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    }

    func write(_ text: String) {
        let time = Date()
        queue.async { [self] in
            guard let line = "\(clock.string(from: time)) [\(getpid())] \(text)\n".data(using: .utf8) else { return }
            if handle == nil { open() }
            if size + UInt64(line.count) > limit {
                try? handle?.close()
                try? FileManager.default.removeItem(at: before)
                try? FileManager.default.moveItem(at: now, to: before)
                open()
            }
            try? handle?.write(contentsOf: line)
            size += UInt64(line.count)
        }
    }

    func flush() { queue.sync {} }

    private func open() {
        if !FileManager.default.fileExists(atPath: now.path) { FileManager.default.createFile(atPath: now.path, contents: nil) }
        handle = try? FileHandle(forWritingTo: now)
        size = (try? handle?.seekToEnd()) ?? 0
    }
}
