import AppKit

@main
enum Tests {
    static func main() {
        // No Dock icon, no menu, never in front.
        NSApplication.shared.setActivationPolicy(.accessory)
        MetalGuard.install()
        let wanted = CommandLine.arguments.dropFirst()
        let all: [(String, () -> Void)] = [
            ("pure", PureTests.run), ("playback", PlaybackTests.run), ("framework", FrameworkTests.run), ("picture", PictureTests.run),
        ]
        for (name, run) in all where wanted.isEmpty || wanted.contains(name) { run() }
        Log.flush()
        print("\(Check.passed) checks hold, \(Check.failed.count) don't")
        exit(Check.failed.isEmpty ? 0 : 1)
    }
}
