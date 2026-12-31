#if os(macOS)
import AppKit
import Security

/// An app that installs itself: opened from its disk image, or from wherever macOS runs a download read-only, it copies
/// its own bundle to Aplicaciones instead of opening. Dragging it there from Finder still works and never shows this. There is no
/// second program to sign and notarize, and it never asks for a password.
public struct SelfInstall: Sendable {
    public enum Found: Equatable, Sendable { case nothing, older(String), same(String), newer(String) }

    public struct Failure: LocalizedError, Equatable {
        public enum Reason: Equatable, Sendable { case running, space, copy(String), signature }
        public let app: String, reason: Reason
        public var errorDescription: String? { text(.es) }
        public func text(_ say: StageLanguage) -> String {
            switch reason {
            case .running: say("\(app) está abierto. Ciérralo y vuelve a intentarlo.", "\(app) is open. Quit it and try again.")
            case .space: say("No hay espacio suficiente en el disco.", "There is not enough space on the disk.")
            case .copy(let why): say("No se pudo copiar: \(why)", "It could not be copied: \(why)")
            case .signature: say("La copia no conserva la firma de \(app), así que la quité. Vuelve a descargar el disco.",
                                 "The copy did not keep the signature of \(app), so I removed it. Download the disk again.")
            }
        }
    }

    /// The app's name, as the person reads it.
    public let app: String
    /// The bundle's name without `.app`: `app`, unless the app keeps another on the disk, as one without accents.
    public let file: String
    public let source: URL
    public let folder: URL
    /// Shows everything and changes nothing.
    public let demo: Bool
    /// The names the same app was installed under before: a copy with one of them and the same identifier is the
    /// previous version, and it goes once the new one is in place.
    public let formerly: [String]
    public var target: URL { folder.appendingPathComponent(file + ".app", isDirectory: true) }

    public init(app: String, file: String? = nil, source: URL, folder: URL, demo: Bool, formerly: [String] = []) {
        (self.app, self.file, self.source, self.folder, self.demo, self.formerly) = (app, file ?? app, source, folder, demo, formerly)
    }

    /// The copies under a former name in this folder. Another app that happens to have that name is not one of them.
    var former: [URL] {
        guard let id = Self.identifier(of: source) else { return [] }
        return formerly.filter { $0 != file }.map { folder.appendingPathComponent($0 + ".app", isDirectory: true) }
            .filter { Self.identifier(of: $0) == id }
    }

    /// What this launch should do instead of opening the app, or nil. `variable` in the environment = `demo` shows the
    /// installer from any place without installing; a folder path installs there, for a test. `--no-install` opens the
    /// app from its disk. The app asks this before it reads or writes anything of its own.
    public static func offered(app: String, file: String? = nil, formerly: [String] = [], variable: String, bundle: URL = Bundle.main.bundleURL,
                               arguments: [String] = CommandLine.arguments,
                               environment: [String: String] = ProcessInfo.processInfo.environment) -> SelfInstall? {
        guard bundle.pathExtension == "app", !arguments.contains("--no-install") else { return nil }
        func install(_ folder: URL, demo: Bool = false) -> SelfInstall {
            SelfInstall(app: app, file: file, source: bundle, folder: folder, demo: demo, formerly: formerly)
        }
        func usual() -> URL { applications(for: file ?? app, formerly: formerly, identifier: identifier(of: bundle)) }
        switch environment[variable] {
        case "demo": return install(usual(), demo: true)
        case let path? where path.hasPrefix("/"):
            return install(URL(fileURLWithPath: path, isDirectory: true))
        default: break
        }
        guard (try? bundle.resourceValues(forKeys: [.volumeIsReadOnlyKey]))?.volumeIsReadOnly == true else { return nil }
        return install(usual())
    }

    /// Where the app already is, so there is never a second one; without it, the shared folder, or the person's own when
    /// their account cannot write there.
    static func applications(for app: String, formerly: [String] = [], identifier id: String? = nil, shared: URL = URL(fileURLWithPath: "/Applications", isDirectory: true),
                             own: URL = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Applications", isDirectory: true)) -> URL {
        let writable = FileManager.default.isWritableFile(atPath: shared.path)
        func has(_ folder: URL) -> Bool {
            version(of: folder.appendingPathComponent(app + ".app")) != nil
                || id != nil && formerly.contains { identifier(of: folder.appendingPathComponent($0 + ".app")) == id }
        }
        if writable, has(shared) { return shared }
        return !writable || has(own) ? own : shared
    }

    public static func version(of app: URL) -> String? { info(app, "CFBundleShortVersionString") }
    static func identifier(of app: URL) -> String? { info(app, "CFBundleIdentifier") }

    private static func info(_ app: URL, _ key: String) -> String? {
        NSDictionary(contentsOf: app.appendingPathComponent("Contents/Info.plist"))?[key] as? String
    }

    public func found() -> Found {
        guard let there = ([target] + former).lazy.compactMap(Self.version(of:)).first else { return .nothing }
        switch there.compare(Self.version(of: source) ?? "0", options: .numeric) {
        case .orderedAscending: return .older(there)
        case .orderedSame: return .same(there)
        case .orderedDescending: return .newer(there)
        }
    }

    /// The installed copy that is open now: replacing it under its feet would lose what it has not saved.
    public func running() -> NSRunningApplication? {
        guard let id = Self.identifier(of: source) else { return nil }
        let paths = ([target] + former).map { $0.resolvingSymlinksInPath().path }
        return NSRunningApplication.runningApplications(withBundleIdentifier: id).first {
            $0.processIdentifier != getpid() && $0.bundleURL.map { paths.contains($0.resolvingSymlinksInPath().path) } == true
        }
    }

    /// Copies next to the target, checks the signature there, and only then takes the place of the one that was. Any
    /// failure leaves the previous one as it was. `progress` goes from 0 to 1 and arrives on the copying thread.
    public func run(progress: @Sendable (Double) -> Void) throws { try place(prepare(progress: progress)) }

    /// The first half: a checked copy next to the target, which nobody sees yet; nil in a demonstration. A task that is
    /// cancelled stops here and leaves nothing behind.
    func prepare(progress: @Sendable (Double) -> Void) throws -> URL? {
        let files = FileManager.default
        if demo { progress(1); return nil }
        let copy = folder.appendingPathComponent(".\(file)-\(UUID().uuidString).app", isDirectory: true)
        var whole = false
        defer { if !whole { discard(copy) } }
        do {
            let entries = try Self.entries(of: source), total = max(1, entries.reduce(0) { $0 + $1.size })
            try files.createDirectory(at: folder, withIntermediateDirectories: true)
            if let free = try? folder.resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey]).volumeAvailableCapacityForImportantUsage,
               free < Int64(total) * 11 / 10 { throw fail(.space) }
            var done = 0
            for entry in entries {
                try Task.checkCancellation()
                let to = entry.path.isEmpty ? copy : copy.appendingPathComponent(entry.path)
                if entry.isFolder { try files.createDirectory(at: to, withIntermediateDirectories: true) }
                else { try files.copyItem(at: source.appendingPathComponent(entry.path), to: to) }
                // The person already accepted this app when they opened it from the disk: macOS does not ask again.
                removexattr(to.path, "com.apple.quarantine", XATTR_NOFOLLOW)
                done += entry.size
                progress(Double(done) / Double(total))
            }
        } catch let error as Failure { throw error } catch let error as CancellationError { throw error } catch { throw fail(.copy(error.localizedDescription)) }
        guard Self.signed(copy, like: source) else { throw fail(.signature) }
        try Task.checkCancellation()
        whole = true
        return copy
    }

    /// The second half, an instant that is not cancelled: the copy takes the place of the one that was.
    func place(_ copy: URL?) throws {
        guard let copy else { return }
        let files = FileManager.default
        defer { discard(copy) }
        guard running() == nil else { throw fail(.running) }
        do {
            if files.fileExists(atPath: target.path) { _ = try files.replaceItemAt(target, withItemAt: copy) }
            else { try files.moveItem(at: copy, to: target) }
        } catch { throw fail(.copy(error.localizedDescription)) }
        // The new one is in place: one that cannot be taken away does not undo it.
        for old in former { try? files.removeItem(at: old) }
    }

    func discard(_ copy: URL?) { if let copy { try? FileManager.default.removeItem(at: copy) } }
    private func fail(_ reason: Failure.Reason) -> Failure { Failure(app: app, reason: reason) }

    private struct Entry { let path: String, size: Int, isFolder: Bool }

    private static func entries(of root: URL) throws -> [Entry] {
        let keys: Set<URLResourceKey> = [.isDirectoryKey, .isSymbolicLinkKey, .fileSizeKey]
        var result = [Entry(path: "", size: 0, isFolder: true)]
        for path in try FileManager.default.subpathsOfDirectory(atPath: root.path) {
            let values = try root.appendingPathComponent(path).resourceValues(forKeys: keys)
            let folder = values.isDirectory == true && values.isSymbolicLink != true
            result.append(Entry(path: path, size: folder ? 0 : values.fileSize ?? 0, isFolder: folder))
        }
        return result
    }

    /// Whole and valid, nested code too, and by the same signer as the one that is running.
    static func signed(_ copy: URL, like source: URL) -> Bool {
        var original: SecStaticCode?, code: SecStaticCode?, requirement: SecRequirement?
        guard SecStaticCodeCreateWithPath(source as CFURL, [], &original) == errSecSuccess, let original,
              SecStaticCodeCreateWithPath(copy as CFURL, [], &code) == errSecSuccess, let code,
              SecCodeCopyDesignatedRequirement(original, [], &requirement) == errSecSuccess else { return false }
        let flags = SecCSFlags(rawValue: kSecCSStrictValidate | kSecCSCheckNestedCode | kSecCSCheckAllArchitectures)
        return SecStaticCodeCheckValidity(code, flags, requirement) == errSecSuccess
    }

    /// The disk image this app was opened from, or nil. macOS may run a download from a read-only place of its own: then
    /// it is the read-only volume that has this same app at its top.
    public var disk: URL? {
        demo ? nil : Self.disk(of: source, among: FileManager.default.mountedVolumeURLs(includingResourceValuesForKeys: Self.volumeKeys) ?? [])
    }
    private static let volumeKeys: [URLResourceKey] = [.volumeIsReadOnlyKey, .volumeIsLocalKey, .volumeIsRootFileSystemKey]
    static func disk(of app: URL, among volumes: [URL]) -> URL? {
        guard let id = identifier(of: app) else { return nil }
        func same(_ other: URL) -> Bool {
            identifier(of: other) == id && ["CFBundleShortVersionString", "CFBundleVersion", "Nu9veBuildID"].allSatisfy { info(other, $0) == info(app, $0) }
        }
        let found = volumes.filter { volume in
            guard let values = try? volume.resourceValues(forKeys: Set(volumeKeys)), values.volumeIsReadOnly == true, values.volumeIsLocal == true,
                  values.volumeIsRootFileSystem != true else { return false }
            return same(volume.appendingPathComponent(app.lastPathComponent, isDirectory: true))
        }
        let here = app.deletingLastPathComponent().resolvingSymlinksInPath().path
        return found.first { $0.resolvingSymlinksInPath().path == here } ?? found.first
    }

    /// Ejects that disk once this process ends, because it runs from there. Without force: if something else uses it, it
    /// stays. It never touches the file that was downloaded.
    public func ejectAfterQuitting() {
        guard let disk else { return }
        Self.eject(disk, after: getpid())
    }
    @discardableResult
    static func eject(_ disk: URL, after process: pid_t) -> Process? {
        let shell = Process()
        shell.executableURL = URL(fileURLWithPath: "/bin/sh")
        shell.currentDirectoryURL = URL(fileURLWithPath: "/", isDirectory: true)
        // Up to 20 s for this process to end, then up to 5 tries.
        shell.arguments = ["-c", """
            n=0; while kill -0 "$1" 2>/dev/null; do n=$((n+1)); [ $n -gt 100 ] && exit 1; sleep 0.2; done
            for n in 1 2 3 4 5; do /usr/bin/hdiutil detach -quiet "$2" && exit 0; sleep 1; done; exit 1
            """, "sh", String(process), disk.path]
        (shell.standardInput, shell.standardOutput, shell.standardError) = (FileHandle.nullDevice, FileHandle.nullDevice, FileHandle.nullDevice)
        do { try shell.run() } catch { return nil }
        return shell
    }

    @MainActor public func open() async throws {
        let how = NSWorkspace.OpenConfiguration()
        // This process has the same identifier: without it, macOS would only bring this window forward.
        how.createsNewApplicationInstance = true
        // The new process can inherit the installer's destination override. It must open as the app.
        how.arguments = ["--no-install"]
        _ = try await NSWorkspace.shared.openApplication(at: target, configuration: how)
    }
}
#endif
