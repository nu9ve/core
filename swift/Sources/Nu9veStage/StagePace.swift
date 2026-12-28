#if os(macOS)
import Foundation

public enum StageStep: Sendable { case welcome, installing, done }

/// The numbers that move a scene, the same as `StagePace` in windows/Nu9ve.Stage, so both installers move alike.
public enum StagePace {
    /// What a scene does while nobody has asked for anything: it breathes.
    public static let idle = 0.06

    /// Where `StageFrame.drive` goes: calm in the welcome, up as the install advances, full at the end.
    public static func drive(_ step: StageStep, _ progress: Double) -> Double {
        switch step {
        case .done: 1
        case .installing: idle + (0.62 - idle) * pow(min(1, max(0, progress)), 1.4)
        case .welcome: idle
        }
    }

    /// One value going to another with a time constant, the same at any frame rate.
    public static func ease(_ from: Double, _ to: Double, _ seconds: Double, _ constant: Double) -> Double {
        constant <= 0 ? to : to + (from - to) * exp(-max(0, seconds) / constant)
    }

    /// Bands half an octave wide, 0…1 over 50 dB.
    static func bands(_ magnitude: [Float]) -> [Double] {
        (0..<16).map { i in
            let low = Int(pow(2, Double(i) * 0.5)), high = max(low + 1, Int(pow(2, Double(i + 1) * 0.5)))
            var peak: Float = 0
            for k in low..<high where k < magnitude.count { peak = max(peak, magnitude[k]) }
            return min(1, max(0, (20 * log10(Double(peak) + 1e-9) + 62) / 50))
        }
    }

    /// The magnitudes of 2ⁿ samples under a Hann window, one per bin up to half the rate.
    static func spectrum(_ signal: [Float]) -> [Float] {
        let n = signal.count
        var re = [Double](repeating: 0, count: n), im = re, j = 0
        for i in 0..<n {
            re[j] = Double(signal[i]) * (0.5 - 0.5 * cos(2 * .pi * Double(i) / Double(n)))
            var bit = n >> 1
            while bit > 0, j & bit != 0 { j ^= bit; bit >>= 1 }
            j ^= bit
        }
        var size = 2
        while size <= n {
            for k in 0..<size / 2 {
                let c = cos(-2 * .pi * Double(k) / Double(size)), s = sin(-2 * .pi * Double(k) / Double(size))
                for a in stride(from: k, to: n, by: size) {
                    let b = a + size / 2, x = re[b] * c - im[b] * s, y = re[b] * s + im[b] * c
                    (re[b], im[b]) = (re[a] - x, im[a] - y)
                    (re[a], im[a]) = (re[a] + x, im[a] + y)
                }
            }
            size <<= 1
        }
        return (0..<n / 2).map { Float((re[$0] * re[$0] + im[$0] * im[$0]).squareRoot() * 4 / Double(n)) }
    }
}
#endif
