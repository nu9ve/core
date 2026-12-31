import Foundation

// nu9ve-controls-v1 §3.2: a readout of the app's own, for what a number with its unit does not say. Pure, Foundation only.

/// How a control writes and reads its value when `ParamSpec` is not enough: a fraction as a percentage, turns as
/// degrees, `+3 st`, `L 30`. The controls take one beside the spec; VoiceOver and the reset menu read it too.
///
/// ```swift
/// ParamText(times: 100, unit: "%")                 // 0.25 reads «25%», and «40» typed is 0.4
/// ParamText(unit: "st", signed: true)              // «+3 st»
/// ParamText { value, _ in value < 0 ? "L \(Int(-value * 100))" : "R \(Int(value * 100))" }
/// ```
public struct ParamText: Sendable {
    let write: @Sendable (Double, String) -> String
    let read: (@Sendable (String) -> Double?)?

    /// - Parameters:
    ///   - read: the value of what a person typed, nil when it is not one. Without it only a plain number in the
    ///     value's own units is read, as the spec does.
    ///   - write: the text of a value, already inside the bounds, with the decimal separator of the language.
    public init(read: (@Sendable (String) -> Double?)? = nil, write: @escaping @Sendable (_ value: Double, _ decimalSeparator: String) -> String) {
        self.write = write
        self.read = read
    }

    /// The value times `factor` with the unit, written and typed alike.
    /// - Parameter signed: writes the plus sign too; zero has none.
    public init(times factor: Double = 1, unit: String = "", fractionDigits: Int = 0, signed: Bool = false) {
        self.init(read: { text in NumberText.parse(text, unit: unit).map { $0 / factor } }, write: { value, separator in
            let shown = value * factor
            let text = NumberText.format(shown, fractionDigits: fractionDigits, unit: unit, decimalSeparator: separator)
            return signed && NumberText.rounded(shown, fractionDigits: fractionDigits) > 0 ? "+" + text : text
        })
    }
}

extension ParamSpec {
    /// The readout, with the app's text when it gives one. A value that is not a number reads as always.
    public func text(_ value: Double, as text: ParamText?, decimalSeparator: String = ",") -> String {
        guard let text, !value.isNaN else { return self.text(value, decimalSeparator: decimalSeparator) }
        return text.write(clamped(value), decimalSeparator)
    }

    /// What a person typed, read with the app's text when it gives one.
    public func parsed(_ typed: String, as text: ParamText?) -> Double? {
        guard let read = text?.read else { return parsed(typed) }
        return read(typed).flatMap { $0.isFinite ? taken($0) : nil }
    }
}
