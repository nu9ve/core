#if os(macOS)
import Foundation

/// The language of the installer's own words. The app says which (`StageSpec.language`) and gives its words in the same one.
public enum StageLanguage: String, CaseIterable, Sendable {
    case es, en

    /// The language the app shows, from its own localizations; Spanish unless it is English. A bundle that declares none
    /// shows Spanish.
    public static func of(_ bundle: Bundle) -> StageLanguage {
        guard !bundle.localizations.isEmpty else { return .es }
        return bundle.preferredLocalizations.first?.hasPrefix("en") == true ? .en : .es
    }

    public func callAsFunction(_ es: String, _ en: String) -> String { self == .en ? en : es }
}
#endif
