import Foundation
import Observation

/// What the machine remembers between launches (§4). Times are Unix seconds.
public struct UpdateState: Codable, Equatable, Sendable {
    public var automatic = true
    public var lastCheck: Double?
    public var found: AvailableRelease?
    public var skipped: String?
    public var laterUntil: Double?

    enum CodingKeys: String, CodingKey {
        case automatic, lastCheck = "last_check", found, skipped, laterUntil = "later_until"
    }

    public init() {}
    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        automatic = try c.decodeIfPresent(Bool.self, forKey: .automatic) ?? true
        lastCheck = try c.decodeIfPresent(Double.self, forKey: .lastCheck)
        found = try c.decodeIfPresent(AvailableRelease.self, forKey: .found)
        skipped = try c.decodeIfPresent(String.self, forKey: .skipped)
        laterUntil = try c.decodeIfPresent(Double.self, forKey: .laterUntil)
    }

    /// The release found, when it is newer than the installed version.
    public func available(installed: String) -> AvailableRelease? {
        guard let found, let new = ReleaseVersion(found.version), let old = ReleaseVersion(installed), new > old else { return nil }
        return found
    }

    /// The release the window should announce now: not a skipped one, nor one put off until later.
    public func notice(installed: String, now: Double) -> AvailableRelease? {
        guard let release = available(installed: installed), let new = ReleaseVersion(release.version) else { return nil }
        if let skipped = skipped.flatMap(ReleaseVersion.init), new <= skipped { return nil }
        // A wait longer than the one given comes from a clock that was wrong.
        if let laterUntil, now < laterUntil, laterUntil - now <= UpdateChecker.laterInterval { return nil }
        return release
    }

    /// Whether a day went by since the last check that answered. A check in the future comes from a wrong clock.
    public func isDue(now: Double) -> Bool {
        guard let lastCheck else { return true }
        return now < lastCheck || now - lastCheck >= UpdateChecker.checkInterval
    }
}

/// Asks whether there is a newer version of the app and decides when to say so (nu9ve-updates-v1 §3 and §4). It never
/// downloads anything: the app draws `notice` and opens its own downloads page.
@MainActor
@Observable
public final class UpdateChecker {
    public nonisolated static let checkInterval: Double = 24 * 3600
    public nonisolated static let retryInterval: Double = 3600
    public nonisolated static let laterInterval: Double = 3 * 24 * 3600

    /// What a check the person asked for said.
    public enum Phase: Equatable, Sendable { case idle, checking, upToDate, available, failed }

    public private(set) var phase: Phase = .idle
    /// What the window announces now; nil almost always.
    public private(set) var notice: AvailableRelease?
    public private(set) var state: UpdateState

    public let installed: String
    @ObservationIgnored private let file: URL?
    @ObservationIgnored private let asksAlone: Bool
    @ObservationIgnored private let ask: @Sendable () async -> UpdateFeed.Answer
    @ObservationIgnored private let now: () -> Double
    @ObservationIgnored private var lastAttempt: Double?
    @ObservationIgnored private var running: Task<UpdateFeed.Answer, Never>?

    /// `file` keeps the state, in the app's own folder (nil: only in memory). With `automatic: false`, as a QA copy,
    /// it only asks when the person does.
    public init(installed: String, file: URL?, automatic: Bool = true,
                now: @escaping () -> Double = { Date().timeIntervalSince1970 },
                ask: @escaping @Sendable () async -> UpdateFeed.Answer) {
        self.installed = installed
        self.file = file
        asksAlone = automatic
        self.now = now
        self.ask = ask
        state = file.flatMap { try? Data(contentsOf: $0) }.flatMap { try? JSONDecoder().decode(UpdateState.self, from: $0) } ?? UpdateState()
        refreshNotice()
    }

    /// The newer release known, also when it was skipped or put off: for About and the menu.
    public var available: AvailableRelease? { state.available(installed: installed) }

    /// The setting: whether to ask alone. What was found stays.
    public var automatic: Bool {
        get { state.automatic }
        set { change { $0.automatic = newValue } }
    }

    /// At launch and each time the app comes back to the front: asks only if it is time.
    public func checkIfDue() async {
        refreshNotice()
        let time = now()
        guard asksAlone, state.automatic, running == nil, state.isDue(now: time) else { return }
        if let lastAttempt, time >= lastAttempt, time - lastAttempt < Self.retryInterval { return }
        lastAttempt = time
        _ = await answer()
    }

    /// The person asked: `phase` always says what came of it.
    public func check() async {
        guard phase != .checking else { return }
        phase = .checking
        let answer = await answer()
        phase = answer == .failed ? .failed : available == nil ? .upToDate : .available
    }

    /// «Después»: the notice comes back in three days.
    public func later() { change { $0.laterUntil = now() + Self.laterInterval } }

    /// «Omitir esta versión»: no notice until there is a greater one.
    public func skip() { change { $0.skipped = available?.version ?? $0.skipped } }

    private func answer() async -> UpdateFeed.Answer {
        let task = running ?? Task { [ask] in await ask() }
        running = task
        let answer = await task.value
        running = nil
        if case .newest(let release) = answer {
            change {
                if $0.found != release { $0.laterUntil = nil }
                $0.found = release
                $0.lastCheck = now()
            }
        }
        return answer
    }

    private func change(_ edit: (inout UpdateState) -> Void) {
        // On a copy: `edit` may read the state.
        var next = state
        edit(&next)
        let changed = next != state
        state = next
        refreshNotice()
        guard changed, let file else { return }
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys]
        // Losing it only means asking again.
        try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? encoder.encode(state).write(to: file, options: .atomic)
    }

    private func refreshNotice() {
        let next = state.notice(installed: installed, now: now())
        if next != notice { notice = next }
    }
}
