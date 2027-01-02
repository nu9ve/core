import Foundation
import Testing
@testable import Nu9veUpdates

/// nu9ve-updates-v1 against `data/updates-examples-v1.json`, and what the checker does around it.
private nonisolated(unsafe) let examples: [String: Any] = {
    let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
        .deletingLastPathComponent().deletingLastPathComponent()
    let data = try! Data(contentsOf: root.appendingPathComponent("data/updates-examples-v1.json"))
    return try! JSONSerialization.jsonObject(with: data) as! [String: Any]
}()
private func cases(_ key: String) -> [[String: Any]] { examples[key] as! [[String: Any]] }

@Test func versionsCompareAsTheExamplesSay() {
    for c in cases("versions") {
        let a = ReleaseVersion(c["a"] as! String), b = ReleaseVersion(c["b"] as! String)
        let order = a.flatMap { a in b.map { b in a < b ? -1 : a > b ? 1 : 0 } }
        #expect(order == c["order"] as? Int, "\(c["a"]!) · \(c["b"]!)")
    }
}

@Test func theListGivesTheReleaseTheExamplesSay() throws {
    for c in cases("lists") {
        let newest = UpdateList.newest(in: try JSONSerialization.data(withJSONObject: c["reply"]!), product: "demo", machine: machine(c))
        #expect((newest != nil) == (c["readable"] as! Bool), "\(c["name"]!)")
        #expect((newest ?? nil)?.version == c["newest"] as? String, "\(c["name"]!)")
    }
    #expect(UpdateList.newest(in: Data(repeating: 32, count: UpdateList.maxBytes + 1), product: "demo", machine: .current) == nil)
    #expect(UpdateList.newest(in: Data("no".utf8), product: "demo", machine: .current) == nil)
}

private func machine(_ c: [String: Any]) -> UpdateMachine {
    let m = c["machine"] as! [String: String]
    return UpdateMachine(platform: m["platform"]!, arch: m["arch"]!, system: m["system"]!)
}

@Test func gitHubGivesTheReleaseTheExamplesSay() async throws {
    for c in cases("github") {
        let feed = GitHubFeed(owner: "owner", repo: "app", product: "demo", machine: machine(c))
        let manifests = c["manifests"] as! [String: String]
        var asked: [String] = []
        let answer = await feed.newest(in: try JSONSerialization.data(withJSONObject: c["reply"]!)) { path in
            asked.append(path)
            return manifests[path].map { Data($0.utf8) }
        }
        let release = (c["newest"] as? String).map { AvailableRelease(version: $0, buildDate: c["build_date"] as! String) }
        #expect(answer == (c["readable"] as! Bool ? .newest(release) : .failed), "\(c["name"]!)")
        #expect(asked == c["asked"] as! [String], "\(c["name"]!)")
    }
    let feed = GitHubFeed(owner: "owner", repo: "app", product: "demo")
    #expect(feed.candidates(in: Data(repeating: 32, count: GitHubFeed.maxListBytes + 1)) == nil)
}

/// Answers by address, and keeps what was asked. One test uses it at a time.
private final class FakeGitHub: URLProtocol {
    struct Reply { var status = 200; var location: String?; var body = Data() }
    nonisolated(unsafe) static var replies: [String: Reply] = [:]
    nonisolated(unsafe) static var asked: [URLRequest] = []

    static func configuration() -> URLSessionConfiguration {
        let configuration = UpdateFeed.configuration()
        configuration.protocolClasses = [FakeGitHub.self]
        return configuration
    }

    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func stopLoading() {}
    override func startLoading() {
        Self.asked.append(request)
        let reply = Self.replies[request.url!.absoluteString] ?? Reply(status: 404)
        let headers = reply.location.map { ["Location": $0] } ?? [:]
        client?.urlProtocol(self, didReceive: HTTPURLResponse(url: request.url!, statusCode: reply.status, httpVersion: nil, headerFields: headers)!, cacheStoragePolicy: .notAllowed)
        client?.urlProtocol(self, didLoad: reply.body)
        client?.urlProtocolDidFinishLoading(self)
    }
}

@Test func gitHubIsAskedForTheListAndOneRedirectionIsFollowed() async throws {
    let c = cases("github")[0]
    let feed = GitHubFeed(owner: "owner", repo: "app", product: "demo", machine: machine(c))
    let list = "https://api.github.com/repos/owner/app/releases?per_page=100"
    let path = (c["asked"] as! [String])[0], manifest = "https://github.com/owner/app/releases/download/\(path)"
    let storage = "https://release-assets.githubusercontent.com/x?sig=1"
    let body = Data((c["manifests"] as! [String: String])[path]!.utf8)
    func answer(_ replies: [String: FakeGitHub.Reply]) async -> UpdateFeed.Answer {
        FakeGitHub.asked = []
        FakeGitHub.replies = replies
        return await feed.fetch(configuration: FakeGitHub.configuration())
    }
    let good: [String: FakeGitHub.Reply] = [
        list: .init(body: try JSONSerialization.data(withJSONObject: c["reply"]!)), manifest: .init(status: 302, location: storage), storage: .init(body: body)
    ]
    #expect(await answer(good) == .newest(AvailableRelease(version: c["newest"] as! String, buildDate: c["build_date"] as! String)))
    #expect(FakeGitHub.asked.map { $0.url!.absoluteString } == [list, manifest, storage])
    for request in FakeGitHub.asked {
        #expect(request.value(forHTTPHeaderField: "User-Agent") == "nu9ve" && request.value(forHTTPHeaderField: "Cookie") == nil)
    }
    for location in ["https://example.test/x", "http://release-assets.githubusercontent.com/x", "https://githubusercontent.com.example.test/x",
                     "https://user@release-assets.githubusercontent.com/x", "/x"] {
        #expect(await answer(good.merging([manifest: .init(status: 302, location: location)]) { $1 }) == .failed, "\(location)")
        #expect(FakeGitHub.asked.count == 2, "\(location)")
    }
    #expect(await answer(good.merging([storage: .init(status: 302, location: storage)]) { $1 }) == .failed, "only once")
    #expect(await answer(good.merging([list: .init(status: 301, location: storage)]) { $1 }) == .failed, "the list is not redirected")
    #expect(await answer(good.merging([list: .init(status: 403)]) { $1 }) == .failed, "the request limit")
    #expect(await GitHubFeed(owner: "a/b", repo: "app", product: "demo").fetch(configuration: FakeGitHub.configuration()) == .failed)
}

/// Against a real repo, only when asked: `NU9VE_UPDATES_LIVE="owner/repo product" swift test --filter theRealReleases`.
@Test(.enabled(if: ProcessInfo.processInfo.environment["NU9VE_UPDATES_LIVE"] != nil)) func theRealReleases() async {
    let asked = ProcessInfo.processInfo.environment["NU9VE_UPDATES_LIVE"]!.split(whereSeparator: { $0 == " " || $0 == "/" }).map(String.init)
    for machine in [UpdateMachine.current, UpdateMachine(platform: "windows", arch: "x64", system: "10.0.26100")] {
        let answer = await GitHubFeed(owner: asked[0], repo: asked[1], product: asked[2], machine: machine).fetch()
        print("\(asked[0])/\(asked[1]) \(machine.platform): \(answer)")
        #expect(answer != .failed)
    }
}

@Test func theNoticeAppearsWhenTheExamplesSay() {
    for c in cases("notices") {
        let s = c["state"] as! [String: Any]
        var state = UpdateState()
        state.found = (s["found"] as? String).map { AvailableRelease(version: $0, buildDate: "2027-01-10") }
        state.skipped = s["skipped"] as? String
        state.laterUntil = s["later_until"] as? Double
        #expect(state.notice(installed: c["installed"] as! String, now: c["now"] as! Double)?.version == c["notice"] as? String, "\(c["name"]!)")
    }
}

@Test func theRequestTellsNothingOfAnyone() async {
    let feed = UpdateFeed(url: URL(string: "https://example.test/list?platform=macos")!, product: "demo")
    #expect(feed.request().allHTTPHeaderFields == [
        "User-Agent": "nu9ve", "Accept-Language": "*", "Accept": "application/json", "Accept-Encoding": "identity"
    ])
    #expect(feed.request().httpShouldHandleCookies == false)
    #expect(UpdateFeed.configuration().httpCookieStorage == nil)
    let plain = UpdateFeed(url: URL(string: "http://example.test/list")!, product: "demo")
    #expect(await plain.fetch() == .failed)
}

/// Answers in order, and counts the questions.
private actor Source {
    private var answers: [UpdateFeed.Answer]
    private(set) var asked = 0
    init(_ answers: [UpdateFeed.Answer]) { self.answers = answers }
    func next() -> UpdateFeed.Answer { asked += 1; return answers.isEmpty ? .failed : answers.removeFirst() }
}

@MainActor private final class Clock { var time: Double = 1_800_000_000 }

@MainActor @Suite struct CheckerTests {
    private let clock = Clock()
    private let file = FileManager.default.temporaryDirectory.appendingPathComponent("nu9ve-updates-\(UUID().uuidString)/updates.json")
    private let new = AvailableRelease(version: "1.2.0", buildDate: "2027-01-10")

    private func checker(_ source: Source, installed: String = "1.0.0", automatic: Bool = true) -> UpdateChecker {
        UpdateChecker(installed: installed, file: file, automatic: automatic, now: { [clock] in clock.time }) { await source.next() }
    }

    @Test func itAsksOnceADayAndRemembers() async {
        defer { try? FileManager.default.removeItem(at: file.deletingLastPathComponent()) }
        let source = Source([.newest(new), .newest(nil)])
        let first = checker(source)
        #expect(first.notice == nil)
        await first.checkIfDue()
        await first.checkIfDue()
        #expect(await source.asked == 1)
        #expect(first.notice == new)
        #expect(first.phase == .idle, "nobody asked for it")
        // Another launch the same day says it without asking again.
        let second = checker(source)
        #expect(second.notice == new)
        await second.checkIfDue()
        #expect(await source.asked == 1)
        clock.time += UpdateChecker.checkInterval
        await second.checkIfDue()
        #expect(await source.asked == 2)
        #expect(second.notice == nil, "a release withdrawn is no longer announced")
        // Once installed there is nothing to say.
        #expect(checker(source, installed: "1.2.0").notice == nil)
    }

    @Test func aFailureSaysNothingAndWaitsAnHour() async {
        defer { try? FileManager.default.removeItem(at: file.deletingLastPathComponent()) }
        let source = Source([.failed, .newest(new)])
        let updates = checker(source)
        await updates.checkIfDue()
        await updates.checkIfDue()
        #expect(await source.asked == 1)
        #expect(updates.notice == nil && updates.phase == .idle && updates.state.lastCheck == nil)
        clock.time += UpdateChecker.retryInterval
        await updates.checkIfDue()
        #expect(updates.notice == new)
    }

    @Test func laterAndSkipQuietTheNotice() async {
        defer { try? FileManager.default.removeItem(at: file.deletingLastPathComponent()) }
        let newer = AvailableRelease(version: "1.3.0", buildDate: "2027-02-10")
        let source = Source([.newest(new), .newest(new), .newest(newer)])
        let updates = checker(source)
        await updates.checkIfDue()
        updates.later()
        #expect(updates.notice == nil && updates.available == new)
        clock.time += UpdateChecker.laterInterval
        await updates.checkIfDue()
        #expect(updates.notice == new)
        updates.skip()
        #expect(updates.notice == nil && checker(source).notice == nil)
        clock.time += UpdateChecker.checkInterval
        await updates.checkIfDue()
        #expect(updates.notice == newer)
    }

    @Test func thePersonAlwaysGetsAnAnswer() async {
        defer { try? FileManager.default.removeItem(at: file.deletingLastPathComponent()) }
        let source = Source([.newest(nil), .failed, .newest(new)])
        let updates = checker(source, automatic: false)
        await updates.checkIfDue()
        #expect(await source.asked == 0, "a QA copy never asks alone")
        await updates.check()
        #expect(updates.phase == .upToDate)
        await updates.check()
        #expect(updates.phase == .failed)
        await updates.check()
        #expect(updates.phase == .available && updates.available == new)
    }

    @Test func theSettingStopsAskingAlone() async {
        defer { try? FileManager.default.removeItem(at: file.deletingLastPathComponent()) }
        let source = Source([.newest(new)])
        checker(source).automatic = false
        let updates = checker(source)
        #expect(updates.automatic == false)
        await updates.checkIfDue()
        #expect(await source.asked == 0)
        await updates.check()
        #expect(updates.phase == .available)
    }

    @Test func aBrokenFileStartsOver() throws {
        defer { try? FileManager.default.removeItem(at: file.deletingLastPathComponent()) }
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("{".utf8).write(to: file)
        #expect(checker(Source([])).state == UpdateState())
    }
}
