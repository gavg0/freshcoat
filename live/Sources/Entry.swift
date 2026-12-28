import ExtensionFoundation
import Foundation

@main
final class FreshcoatLive: NSObject, AppExtension {
    override required init() {
        super.init()
        let info = ProcessInfo.processInfo
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") ?? "?"
        Log.line("start: \(version) on macOS \(info.operatingSystemVersionString)")
        MetalGuard.install()
        if !Wire.missing.isEmpty { Log.line("framework: missing \(Wire.missing.joined(separator: ", "))") }
        if Wire.isOlder { Log.line("framework: the older shape") }
        SettingsPush.start(engine: .shared)
        Engine.shared.start(missing: Wire.missing)
    }

    var configuration: some AppExtensionConfiguration { LiveConfiguration() }
}
