import Foundation

/// What every display shows, from `scene.json`.
struct Scene: Equatable {
    struct Picture: Equatable {
        var still: String
        var loop: String?
        /// The part of the loop that is seen, in shares from the top left. Nil: all of it, filling the display.
        var crop: CGRect?
    }

    var revision: UInt16
    var displays: [String: Picture]
    var other: Picture?

    struct Unreadable: Error, CustomStringConvertible {
        let description: String
    }

    init(revision: UInt16, displays: [String: Picture], other: Picture?) {
        self.revision = revision
        self.displays = displays
        self.other = other
    }

    init(_ data: Data) throws {
        guard let file = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw Unreadable(description: "not an object")
        }
        let version = (file["version"] as? NSNumber)?.intValue
        guard version == 1 else { throw Unreadable(description: "version \(version.map(String.init) ?? "missing")") }
        guard let revision = file["revision"] as? NSNumber else { throw Unreadable(description: "no revision") }
        self.revision = UInt16(truncatingIfNeeded: revision.int64Value)
        displays = [:]
        for (id, entry) in file["displays"] as? [String: Any] ?? [:] {
            displays[id.uppercased()] = Picture(entry)
        }
        other = Picture(file["other"])
        guard other != nil || !displays.isEmpty else { throw Unreadable(description: "no picture in it") }
    }

    /// Previews show the main display's picture, and so does a display Freshcoat has no entry for.
    func picture(for display: String?, preview: Bool = false) -> Picture? {
        if !preview, let display, let own = displays[display.uppercased()] { return own }
        return other
    }
}

extension Scene.Picture {
    init?(_ entry: Any?) {
        guard let entry = entry as? [String: Any], let still = entry["still"] as? String, still.hasPrefix("/") else { return nil }
        self.still = still
        loop = (entry["loop"] as? String).flatMap { $0.hasPrefix("/") ? $0 : nil }
        crop = Self.crop(entry["crop"])
    }

    private static func crop(_ value: Any?) -> CGRect? {
        guard let sides = (value as? [NSNumber])?.map(\.doubleValue), sides.count == 4, sides.allSatisfy(\.isFinite) else { return nil }
        let whole = CGRect(x: 0, y: 0, width: 1, height: 1)
        let part = CGRect(x: sides[0], y: sides[1], width: sides[2], height: sides[3]).intersection(whole)
        guard sides[2] > 0, sides[3] > 0, !part.isNull, part.width > 0.01, part.height > 0.01 else { return nil }
        return part.width > 0.9999 && part.height > 0.9999 ? nil : part
    }
}

/// Tells a rewritten file from the one that was read, without reading it.
struct FileMark: Equatable {
    let volume: Int32
    let node: UInt64
    let size: Int64
    let changed: Double

    init?(_ path: String) {
        var info = stat()
        guard stat(path, &info) == 0 else { return nil }
        volume = info.st_dev
        node = info.st_ino
        size = info.st_size
        changed = Double(info.st_mtimespec.tv_sec) + Double(info.st_mtimespec.tv_nsec) / 1_000_000_000
    }
}
