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

    public func request() -> URLRequest {
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalAndRemoteCacheData, timeoutInterval: 10)
        request.httpShouldHandleCookies = false
        // The system would fill these in with the app's version, the system's and the person's languages.
        request.setValue("nu9ve", forHTTPHeaderField: "User-Agent")
        request.setValue("*", forHTTPHeaderField: "Accept-Language")
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        request.setValue("identity", forHTTPHeaderField: "Accept-Encoding")
        return request
    }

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
        guard url.scheme == "https" else { return .failed }
        let session = URLSession(configuration: configuration)
        defer { session.invalidateAndCancel() }
        do {
            let (bytes, response) = try await session.bytes(for: request(), delegate: NoRedirects())
            guard (response as? HTTPURLResponse)?.statusCode == 200,
                  response.expectedContentLength <= Int64(UpdateList.maxBytes) else { return .failed }
            var data = Data()
            for try await byte in bytes {
                guard data.count < UpdateList.maxBytes else { return .failed }
                data.append(byte)
            }
            return read(data)
        } catch { return .failed }
    }

    public func read(_ data: Data) -> Answer {
        UpdateList.newest(in: data, product: product, machine: machine).map { .newest($0) } ?? .failed
    }

    private final class NoRedirects: NSObject, URLSessionTaskDelegate {
        func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                        newRequest request: URLRequest) async -> URLRequest? { nil }
    }
}
