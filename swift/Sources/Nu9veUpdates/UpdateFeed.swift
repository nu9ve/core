import Foundation

/// Where an app's list is. The request is the same for everyone (§3): nothing in it tells the installed version, the
/// account, the machine or the language, and a redirection is not followed.
public struct UpdateFeed: Sendable {
    public enum Answer: Equatable, Sendable {
        case failed
        /// The newest release for this machine; nil when none is published for it.
        case newest(AvailableRelease?)
    }

    public let url: URL
    public let product: String
    public let machine: UpdateMachine

    /// `url` answers with the list of `product`. Only `https`: any other address always fails.
    public init(url: URL, product: String, machine: UpdateMachine = .current) {
        self.url = url
        self.product = product
        self.machine = machine
    }

    public func request() -> URLRequest { UpdateRequest.make(url) }

    public static func configuration() -> URLSessionConfiguration {
        let configuration = URLSessionConfiguration.ephemeral
        configuration.urlCache = nil
        configuration.urlCredentialStorage = nil
        configuration.httpCookieStorage = nil
        configuration.httpCookieAcceptPolicy = .never
        configuration.httpShouldSetCookies = false
        configuration.waitsForConnectivity = false
        configuration.timeoutIntervalForRequest = 10
        configuration.timeoutIntervalForResource = 20
        return configuration
    }

    public func fetch(configuration: URLSessionConfiguration = UpdateFeed.configuration()) async -> Answer {
        let session = URLSession(configuration: configuration)
        defer { session.invalidateAndCancel() }
        guard let reply = await UpdateRequest.get(url, limit: UpdateList.maxBytes, in: session), reply.status == 200 else { return .failed }
        return read(reply.body)
    }

    public func read(_ data: Data) -> Answer {
        UpdateList.newest(in: data, product: product, machine: machine).map { .newest($0) } ?? .failed
    }
}
