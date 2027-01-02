import CryptoKit
import Foundation

/// The releases of an app's public repo on GitHub, as its list (nu9ve-updates-v1 §1.1). Each system may have its own
/// releases, with its own versions. The app gives `fetch` to its `UpdateChecker`; what is asked is the same for
/// everyone, and the installed version never changes it.
public struct GitHubFeed: Sendable {
    public static let maxListBytes = 4 << 20
    public static let maxManifestBytes = 64 << 10
    public static let maxManifests = 5

    public let owner: String
    public let repo: String
    public let product: String
    public let machine: UpdateMachine

    public init(owner: String, repo: String, product: String, machine: UpdateMachine = .current) {
        self.owner = owner
        self.repo = repo
        self.product = product
        self.machine = machine
    }

    /// The manifest of a release for this system.
    struct Candidate: Sendable {
        let version: ReleaseVersion
        let text: String
        /// `tag/name`.
        let path: String
        let digest: String
        /// What the release carries.
        let files: Set<String>
    }

    var listURL: URL? { address("https://api.github.com/repos/\(owner)/\(repo)/releases?per_page=100") }
    func manifestURL(_ path: String) -> URL? { address("https://github.com/\(owner)/\(repo)/releases/download/\(path)") }

    public func fetch(configuration: URLSessionConfiguration = UpdateFeed.configuration()) async -> UpdateFeed.Answer {
        let session = URLSession(configuration: configuration)
        defer { session.invalidateAndCancel() }
        return await fetch { url, limit in await UpdateRequest.get(url, limit: limit, in: session) }
    }

    /// The same over `get`, which makes one request of at most that many bytes and does not follow redirections.
    func fetch(get: (URL, Int) async -> UpdateRequest.Reply?) async -> UpdateFeed.Answer {
        guard let listURL, let list = await get(listURL, Self.maxListBytes), list.status == 200 else { return .failed }
        return await newest(in: list.body) { path in
            guard let url = manifestURL(path), let first = await get(url, Self.maxManifestBytes) else { return nil }
            if first.status == 200 { return first.body }
            // The only redirection that is followed, and once: what comes is checked against the list's digest.
            guard (300..<400).contains(first.status), let next = first.location.flatMap(Self.storage),
                  let second = await get(next, Self.maxManifestBytes), second.status == 200 else { return nil }
            return second.body
        }
    }

    /// The newest release this machine can use. `download` gives a manifest by `tag/name`, or nil if it could not.
    func newest(in list: Data, download: (String) async -> Data?) async -> UpdateFeed.Answer {
        guard let candidates = candidates(in: list) else { return .failed }
        for candidate in candidates.prefix(Self.maxManifests) {
            guard let manifest = await download(candidate.path) else { return .failed }
            if let release = read(manifest, of: candidate) { return .newest(release) }
        }
        return .newest(nil)
    }

    /// The manifests of this system, the greatest version first. nil: this is not a list of releases.
    func candidates(in list: Data) -> [Candidate]? {
        guard list.count <= Self.maxListBytes, let releases = try? JSONSerialization.jsonObject(with: list) as? [Any] else { return nil }
        let start = "\(product)-", end = "-\(machine.platform).json"
        var found: [Candidate] = []
        for case let release as [String: Any] in releases {
            guard release["draft"] as? Bool == false, release["prerelease"] as? Bool == false,
                  let tag = release["tag_name"] as? String, Self.isPlain(tag), let assets = release["assets"] as? [Any] else { continue }
            let ready = assets.compactMap { $0 as? [String: Any] }.filter { $0["state"] as? String == "uploaded" && $0["name"] is String }
            let files = Set(ready.compactMap { $0["name"] as? String })
            for asset in ready {
                guard let name = asset["name"] as? String, name.hasPrefix(start), name.hasSuffix(end), name.count > start.count + end.count,
                      let digest = asset["digest"] as? String, digest.hasPrefix("sha256:") else { continue }
                let text = String(name.dropFirst(start.count).dropLast(end.count))
                guard let version = ReleaseVersion(text) else { continue }
                found.append(Candidate(version: version, text: text, path: "\(tag)/\(name)", digest: digest, files: files))
            }
        }
        return found.enumerated().sorted { ($1.element.version, $0.offset) < ($0.element.version, $1.offset) }.map(\.element)
    }

    /// nil: it is not the manifest the list names, or not one for this machine.
    func read(_ manifest: Data, of candidate: Candidate) -> AvailableRelease? {
        let digest = SHA256.hash(data: manifest).map { String(format: "%02x", $0) }.joined()
        guard "sha256:\(digest)" == candidate.digest, var shown = try? JSONSerialization.jsonObject(with: manifest) as? [String: Any],
              shown["product"] as? String == product,
              shown["version"] as? String == candidate.text || shown["build"] as? String == candidate.text,
              let file = shown["file"] as? String, candidate.files.contains(file) else { return nil }
        shown["version"] = candidate.text
        return UpdateList.row(shown, for: machine)?.1
    }

    /// Where GitHub keeps the files of a release.
    static func storage(_ location: String) -> URL? {
        guard let url = URL(string: location), url.scheme == "https", url.user == nil, url.port == nil,
              url.host()?.hasSuffix(".githubusercontent.com") == true else { return nil }
        return url
    }

    private func address(_ text: String) -> URL? { Self.isPlain(owner) && Self.isPlain(repo) ? URL(string: text) : nil }

    /// Letters, numbers and `. _ + -`, starting with a letter or a number.
    private static func isPlain(_ text: String) -> Bool {
        guard let first = text.utf8.first, isLetterOrNumber(first) else { return false }
        return text.utf8.allSatisfy { isLetterOrNumber($0) || [43, 45, 46, 95].contains($0) }
    }
    private static func isLetterOrNumber(_ b: UInt8) -> Bool { (48...57).contains(b) || (65...90).contains(b) || (97...122).contains(b) }
}
