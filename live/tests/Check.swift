import Foundation

/// Counts what holds and what doesn't.
enum Check {
    private(set) static var passed = 0
    private(set) static var failed: [String] = []
    private static var group = ""

    static func group(_ name: String, _ body: () throws -> Void) {
        group = name
        let before = failed.count
        do { try body() } catch { fail("threw \(error)") }
        let more = failed.count - before
        print(more == 0 ? "ok   \(name)" : "FAIL \(name), \(more) times")
        fflush(stdout)
    }

    static func that(_ holds: Bool, _ what: @autoclosure () -> String, line: Int = #line) {
        if holds { passed += 1 } else { fail("\(what()) (line \(line))") }
    }

    static func same<Value: Equatable>(_ value: Value, _ expected: Value, _ what: String = "", line: Int = #line) {
        that(value == expected, "\(what) is \(value), not \(expected)", line: line)
    }

    static func fail(_ what: String) {
        failed.append("\(group): \(what)")
        let count = failed.count { $0.hasPrefix(group + ":") }
        if count <= 6 { print("     \(group): \(what)") }
    }
}

/// Runs the main run loop, where notifications and timers live, until something holds.
@discardableResult
func wait(_ longest: TimeInterval, until holds: () -> Bool = { false }) -> Bool {
    let end = Date(timeIntervalSinceNow: longest)
    while Date() < end {
        if holds() { return true }
        RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.004))
    }
    return holds()
}
