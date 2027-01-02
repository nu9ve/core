import Foundation

/// The request every check makes (§3): the same for everyone, without following a redirection.
enum UpdateRequest {
    struct Reply: Sendable {
        var status = 200
        var location: String?
        var body = Data()
    }

    static func make(_ url: URL) -> URLRequest {
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalAndRemoteCacheData, timeoutInterval: 10)
        request.httpShouldHandleCookies = false
        // The system would fill these in with the app's version, the system's and the person's languages.
        request.setValue("nu9ve", forHTTPHeaderField: "User-Agent")
        request.setValue("*", forHTTPHeaderField: "Accept-Language")
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        request.setValue("identity", forHTTPHeaderField: "Accept-Encoding")
        return request
    }

    /// nil: no answer, or one of more than `limit` bytes. The body is read only with a 200.
    static func get(_ url: URL, limit: Int, in session: URLSession) async -> Reply? {
        guard url.scheme == "https" else { return nil }
        do {
            let (bytes, response) = try await session.bytes(for: make(url), delegate: NoRedirects())
            guard let response = response as? HTTPURLResponse else { return nil }
            guard response.statusCode == 200 else {
                bytes.task.cancel()
                return Reply(status: response.statusCode, location: response.value(forHTTPHeaderField: "Location"), body: Data())
            }
            guard response.expectedContentLength <= Int64(limit) else { return nil }
            var data = Data()
            for try await byte in bytes {
                guard data.count < limit else { return nil }
                data.append(byte)
            }
            return Reply(status: 200, location: nil, body: data)
        } catch { return nil }
    }

    private final class NoRedirects: NSObject, URLSessionTaskDelegate {
        func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                        newRequest request: URLRequest) async -> URLRequest? { nil }
    }
}
