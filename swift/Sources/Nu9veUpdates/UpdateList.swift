import Foundation

/// A version that can be compared (nu9ve-updates-v1 §2): one to four numbers; what is missing is zero.
public struct ReleaseVersion: Comparable, Hashable, Sendable {
    private let parts: [Int]

    /// nil for anything else, a preliminary version included: it is not announced.
    public init?(_ text: String) {
        let pieces = text.split(separator: ".", omittingEmptySubsequences: false)
        guard (1...4).contains(pieces.count),
              pieces.allSatisfy({ (1...9).contains($0.utf8.count) && $0.utf8.allSatisfy { (48...57).contains($0) } }) else { return nil }
        let numbers = pieces.compactMap { Int($0) }
        parts = numbers + Array(repeating: 0, count: 4 - numbers.count)
    }

    public static func < (a: ReleaseVersion, b: ReleaseVersion) -> Bool { a.parts.lexicographicallyPrecedes(b.parts) }
}

/// A published version of the app, as the app needs it.
public struct AvailableRelease: Codable, Hashable, Sendable {
    public let version: String
    /// `YYYY-MM-DD`: what a license compares with its own date.
    public let buildDate: String

    public init(version: String, buildDate: String) {
        self.version = version
        self.buildDate = buildDate
    }

    enum CodingKeys: String, CodingKey { case version, buildDate = "build_date" }
}

/// What a release has to match to run here.
public struct UpdateMachine: Hashable, Sendable {
    public let platform: String
    public let arch: String
    public let system: String

    public init(platform: String, arch: String, system: String) {
        self.platform = platform
        self.arch = arch
        self.system = system
    }

    public static var current: UpdateMachine {
        let v = ProcessInfo.processInfo.operatingSystemVersion
        #if arch(arm64)
        let arch = "arm64"
        #else
        let arch = "x64"
        #endif
        return UpdateMachine(platform: "macos", arch: arch, system: "\(v.majorVersion).\(v.minorVersion).\(v.patchVersion)")
    }
}

/// The public list of releases (§1) and the one this machine can use (§2).
public enum UpdateList {
    public static let maxBytes = 1 << 20

    /// The newest release for `machine`, or `.some(nil)` when there is none. nil when this is not the list of
    /// `product`. A row that cannot be read is skipped.
    public static func newest(in data: Data, product: String, machine: UpdateMachine) -> AvailableRelease?? {
        guard data.count <= maxBytes, let reply = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              reply["ok"] as? Bool == true, let list = reply["data"] as? [String: Any],
              list["product"] as? String == product, let rows = list["releases"] as? [Any] else { return nil }
        let usable = rows.compactMap { row(($0 as? [String: Any]) ?? [:], for: machine) }
        return .some(usable.max { $0.0 < $1.0 }?.1)
    }

    private static func row(_ row: [String: Any], for machine: UpdateMachine) -> (ReleaseVersion, AvailableRelease)? {
        guard let text = row["version"] as? String, let version = ReleaseVersion(text),
              row["platform"] as? String == machine.platform,
              let date = row["build_date"] as? String, isDay(date) else { return nil }
        if let arch = present(row["arch"]) {
            guard let arch = arch as? String, arch == machine.arch || arch == "universal" else { return nil }
        }
        if let minimum = present(row["minimum_system"]) {
            guard let minimum = (minimum as? String).flatMap(ReleaseVersion.init),
                  let system = ReleaseVersion(machine.system), minimum <= system else { return nil }
        }
        return (version, AvailableRelease(version: text, buildDate: date))
    }

    private static func present(_ value: Any?) -> Any? { value is NSNull ? nil : value }

    private static func isDay(_ text: String) -> Bool {
        let bytes = Array(text.utf8)
        return bytes.count == 10 && bytes.enumerated().allSatisfy { i, b in i == 4 || i == 7 ? b == 45 : (48...57).contains(b) }
    }
}
