// Parts follow LiveWall and Phosphene, see ../NOTICE.md.
import CryptoKit
import Foundation
import ImageIO

/// The page System Settings shows: one group with one item. The shapes are those of the private WallpaperTypes.
enum SettingsPage {
    static let key = "WallpaperSettingsViewModels"

    static func models(for scene: Scene?) throws -> AnyObject {
        let models = self.page(thumbnail: scene.flatMap { $0.other ?? $0.displays.values.first }.flatMap { thumbnail(of: $0.still) })
        return try Wire.decode("WallpaperSettingsViewModelsXPC") { try $0.encodeEncodable(models, forKey: key) }
    }

    static func page(thumbnail: URL?) -> Models {
        // An empty page would be kept by macOS and hide Freshcoat for good, so there is one without a picture too.
        let picture = Thumbnail(image: .init(url: thumbnail ?? URL(fileURLWithPath: "/System/Library/CoreServices/DefaultDesktop.heic")))
        let id = ChoiceID(
            id: Names.choice,
            descriptor: .init(provider: Names.bundle, identifier: Names.choice, files: [], configuration: Data(Names.choice.utf8)))
        let choice = Choice(
            id: id, provider: Names.bundle, identifier: Names.choice, name: "Freshcoat",
            localizedDescription: "The picture Freshcoat shows right now. It moves on the lock screen.", thumbnail: picture,
            isDownloaded: true, options: []
        )
        let item = Item(
            id: id, localizedName: "Freshcoat", thumbnail: picture, choice: choice, contentBadge: ["video": [:]], showInTopLevel: true,
            sortOrder: 0,
            disposability: ["none": [:]]
        )
        let group = Group(
            id: .init(id: "freshcoat"), items: [item], localizedName: "Freshcoat", disposability: ["none": [:]], sortOrder: -100,
            sortID: .init(id: "com.apple.wallpaper.aerials"), shouldHideItemLabels: false
        )
        let page = Page(groups: [group], refreshPolicy: ["default": [:]], isModificationDisabled: false)
        return Models(desktop: page, screenSaver: page)
    }

    /// A small picture in the container. macOS keeps thumbnails by address, so another still gets another name.
    private static func thumbnail(of still: String) -> URL? {
        let mark = FileMark(still).map { "\($0.node) \($0.changed)" } ?? ""
        let hash = SHA256.hash(data: Data("\(still) \(mark)".utf8)).prefix(8).map { String(format: "%02x", $0) }.joined()
        let file = Places.documents.appendingPathComponent("thumbnail-\(hash).jpg")
        let files = FileManager.default
        if files.fileExists(atPath: file.path) { return file }
        let options =
            [
                kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceThumbnailMaxPixelSize: 640,
                kCGImageSourceCreateThumbnailWithTransform: true,
            ] as CFDictionary
        try? files.createDirectory(at: Places.documents, withIntermediateDirectories: true)
        guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: still) as CFURL, nil),
            let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options),
            let data = CFDataCreateMutable(nil, 0), let target = CGImageDestinationCreateWithData(data, "public.jpeg" as CFString, 1, nil)
        else {
            Log.line("settings: no thumbnail of \(still)")
            return nil
        }
        CGImageDestinationAddImage(target, image, [kCGImageDestinationLossyCompressionQuality: 0.85] as CFDictionary)
        // Whatever has the name is whole: it is never written again.
        guard CGImageDestinationFinalize(target), (try? (data as Data).write(to: file, options: .atomic)) != nil else {
            Log.line("settings: the thumbnail of \(still) can't be written")
            return nil
        }
        let old =
            (try? files.contentsOfDirectory(at: Places.documents, includingPropertiesForKeys: [.contentModificationDateKey]))?
            .filter { $0.lastPathComponent.hasPrefix("thumbnail-") }
            .sorted { modified($0) > modified($1) } ?? []
        for file in old.dropFirst(6) { try? files.removeItem(at: file) }
        return file
    }

    private static func modified(_ file: URL) -> Date {
        (try? file.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast
    }

    // MARK: Shapes

    /// An enum case without values, as Swift writes it.
    typealias Case = [String: [String: String]]

    struct Models: Encodable { var desktop: Page; var screenSaver: Page }
    struct Page: Encodable { var groups: [Group]; var refreshPolicy: Case; var isModificationDisabled: Bool }
    struct Name: Encodable { var id: String }

    struct Group: Encodable {
        var id: Name
        var items: [Item]
        var localizedName: String
        var disposability: Case
        var sortOrder: Int
        var sortID: Name
        var shouldHideItemLabels: Bool
    }

    struct Item: Encodable {
        var id: ChoiceID
        var localizedName: String
        var thumbnail: Thumbnail
        var choice: Choice
        var contentBadge: Case
        var showInTopLevel: Bool
        var sortOrder: Int
        var disposability: Case
    }

    struct Choice: Encodable {
        var id: ChoiceID
        var provider: String
        var identifier: String
        var name: String
        var localizedDescription: String
        var thumbnail: Thumbnail
        var isDownloaded: Bool
        var options: [String]
    }

    struct ChoiceID: Encodable {
        struct Descriptor: Encodable { var provider: String; var identifier: String; var files: [URL]; var configuration: Data }
        var id: String
        var descriptor: Descriptor
    }

    struct Thumbnail: Encodable {
        struct Image: Encodable { var url: URL }
        var image: Image
    }
}

/// macOS keeps the page and asks again only after an update, so it is told whenever the picture changes.
enum SettingsPush {
    static let queue = DispatchQueue(label: "dev.gavg.freshcoat.live.settings", qos: .utility)
    private static var handlers: [Handler] = []
    private static var waiting: DispatchWorkItem?
    private static var pushed: Scene.Picture?
    private static var latest: Scene?

    static func start(engine: Engine) {
        engine.sceneChanged = { scene in
            queue.async {
                latest = scene
                schedule()
            }
        }
    }

    /// The same page for an agent that asks. A picture is decoded for it, which would hold up the frames on the engine's queue.
    static func page(for scene: Scene?, then: @escaping (Result<AnyObject, Error>) -> Void) {
        queue.async(qos: .userInitiated, flags: .enforceQoS) { then(Result { try SettingsPage.models(for: scene) }) }
    }

    static func remember(_ handler: Handler) {
        queue.async {
            handlers.append(handler)
            schedule()
        }
    }

    static func forget(_ handler: Handler) {
        queue.async {
            handlers.removeAll { $0 === handler }
            handler.agent = nil
        }
    }

    private static func schedule() {
        waiting?.cancel()
        let item = DispatchWorkItem { push() }
        waiting = item
        queue.asyncAfter(deadline: .now() + 2, execute: item)
    }

    private static func push() {
        let picture = latest.flatMap { $0.other ?? $0.displays.values.first }
        guard !handlers.isEmpty, let picture, picture != pushed else { return }
        do {
            let models = try SettingsPage.models(for: latest)
            pushed = picture
            for handler in handlers {
                handler.agent?.updateSettingsViewModels(models) { error in
                    Log.line("settings: told the agent\(error.map { ", \($0.logged)" } ?? "")")
                }
            }
        } catch {
            Log.line("settings: nothing to tell, \(error.logged)")
        }
    }
}
