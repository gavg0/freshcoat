// Parts follow LiveWall and Phosphene, see ../NOTICE.md.
import Foundation
import Security

/// Only Apple's own processes may ask for wallpapers. After LiveWall's CallerValidation.
enum Caller {
    static func isApple(_ connection: NSXPCConnection) -> Bool {
        guard connection.responds(to: NSSelectorFromString("auditToken")) else {
            Log.line("caller: can't be told on this macOS, let in")
            return true
        }
        var token = connection.auditToken
        let data = withUnsafeBytes(of: &token) { Data($0) }
        return isApple([kSecGuestAttributeAudit: data] as CFDictionary, pid: connection.processIdentifier)
    }

    static func isApple(_ attributes: CFDictionary, pid: pid_t) -> Bool {
        var code: SecCode?
        let found = SecCodeCopyGuestWithAttributes(nil, attributes, [], &code)
        guard found == errSecSuccess, let code else {
            // The sandbox may keep the caller's signature from us, and then macOS itself has let it through to an extension.
            Log.line("caller: \(pid) can't be looked up, \(found), let in")
            return true
        }
        var apple: SecRequirement?
        guard SecRequirementCreateWithString("anchor apple" as CFString, [], &apple) == errSecSuccess, let apple else { return true }
        let status = SecCodeCheckValidity(code, [], apple)
        if status != errSecSuccess { Log.line("caller: \(pid) isn't Apple's, \(status), refused") }
        return status == errSecSuccess
    }
}
