#if os(macOS)
import AVFoundation

/// The music of one style: an entrance and a loop in two takes of the same music, `calm` while it waits and `full` while
/// it installs, and its effects, each in a slot of one file. The same files as `StageTrack` in windows/Nu9ve.Stage.
public struct StageTrack: Hashable, Sendable {
    public var calm: URL, full: URL, effects: URL
    /// Seconds: the entrance, the loop after it, one beat, and the place each effect takes in its file.
    public var intro: Double, loop: Double, beat: Double, slot: Double
    /// The effects in the order of the file: hover0…2, select, shift, start, tick0…9, done, back, open.
    public var names: [String]

    public init(calm: URL, full: URL, effects: URL, intro: Double, loop: Double, beat: Double, slot: Double, names: [String]) {
        (self.calm, self.full, self.effects) = (calm, full, effects)
        (self.intro, self.loop, self.beat, self.slot, self.names) = (intro, loop, beat, slot, names)
    }

    /// The files as the suite's Setups name them: `calma.m4a`, `lleno.m4a` and `efectos.m4a`, a one-bar entrance and a
    /// sixteen-bar loop in 4/4.
    public init(folder: URL, bpm: Double) {
        let beat = 60 / bpm
        self.init(calm: folder.appendingPathComponent("calma.m4a"), full: folder.appendingPathComponent("lleno.m4a"),
                  effects: folder.appendingPathComponent("efectos.m4a"), intro: beat * 4, loop: beat * 64, beat: beat, slot: 3.2, names: Self.suite)
    }
    public static let suite = ["hover0", "hover1", "hover2", "select", "shift", "start"] + (0...9).map { "tick\($0)" } + ["done", "back", "open"]
}

/// Plays a track: an ornament. Without a device or a file, the installer goes on in silence.
final class StageSound: @unchecked Sendable {
    static let rate = 44_100.0, listen = 1024

    private final class Take: Sendable {
        let track: StageTrack, calm: [Float], full: [Float], effects: [String: [Float]], loop: Int, end: Int
        init?(_ track: StageTrack) {
            self.track = track
            loop = Int((track.loop * StageSound.rate).rounded())
            end = Int(((track.intro + track.loop + 0.3) * StageSound.rate).rounded())
            guard loop > 0, let calm = Self.decode(track.calm), let full = Self.decode(track.full), min(calm.count, full.count) / 2 >= end else { return nil }
            (self.calm, self.full) = (calm, full)
            var found: [String: [Float]] = [:]
            if let all = Self.decode(track.effects) {
                let size = Int(track.slot * StageSound.rate) * 2
                for (i, name) in track.names.enumerated() where i * size < all.count {
                    found[name] = Self.trim(all[(i * size)..<min(all.count, (i + 1) * size)])
                }
            }
            effects = found
        }
        /// Interleaved stereo at 44.1 kHz; at any other rate the effects would be out of their slots.
        private static func decode(_ url: URL) -> [Float]? {
            guard let file = try? AVAudioFile(forReading: url), file.processingFormat.sampleRate == StageSound.rate,
                  let buffer = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: AVAudioFrameCount(file.length)),
                  (try? file.read(into: buffer)) != nil, let data = buffer.floatChannelData else { return nil }
            let right = file.processingFormat.channelCount > 1 ? data[1] : data[0]
            var samples = [Float](repeating: 0, count: Int(buffer.frameLength) * 2)
            for i in 0..<Int(buffer.frameLength) { samples[i * 2] = data[0][i]; samples[i * 2 + 1] = right[i] }
            return samples
        }
        /// An effect without the silence around it: a click answers at once.
        private static func trim(_ samples: ArraySlice<Float>) -> [Float] {
            let base = samples.startIndex
            var first = 0, last = samples.count
            while first < samples.count, abs(samples[base + first]) < 0.0012 { first += 1 }
            while last > first, abs(samples[base + last - 1]) < 0.0004 { last -= 1 }
            guard last > first else { return [] }
            return Array(samples[(base + max(0, (first & ~1) - 64))..<(base + min(samples.count, (last + 1) & ~1))])
        }
    }
    private struct Voice { let samples: [Float]; let gain: Float; let entrance: Bool; var at = 0 }
    private struct Playing { let take: Take; var at = 0, part = 0.0, gain: Float = 0, leaving = false }

    // Everything below is read and written under `lock`, except `engine`, which only the main actor touches.
    private let lock = NSLock()
    private var takes: [StageTrack: Take] = [:], music: [Playing] = [], voices: [Voice] = []
    private var heard = [Float](repeating: 0, count: listen), heardAt = 0, lastBeat = -1.0
    private var energy: Float = 0, energyGoal: Float = 0, master: Float = 0, masterGoal: Float = 0
    private var rate = 1.0, rateGoal = 1.0, change: StageInsert?
    private var engine: AVAudioEngine?

    /// Reads a track, once. Nil files leave it silent.
    func load(_ track: StageTrack) async {
        if lock.withLock({ takes[track] != nil }) { return }
        guard let made = await Task.detached(priority: .userInitiated, operation: { Take(track) }).value else { return }
        lock.withLock { takes[track] = made }
    }
    /// Starts a track from its entrance; the one that sounded leaves.
    func play(_ track: StageTrack) {
        lock.withLock {
            guard let take = takes[track], music.last.map({ $0.take !== take || $0.leaving }) ?? true else { return }
            for i in music.indices { music[i].leaving = true }
            music.append(Playing(take: take))
            lastBeat = -1
        }
    }
    /// The music leaves; an effect that sounds ends by itself.
    func leave() { lock.withLock { for i in music.indices { music[i].leaving = true } } }
    /// Turns the sound on or off, with a short fade.
    @MainActor func turn(_ on: Bool) {
        lock.withLock { masterGoal = on ? 0.62 : 0 }
        if on, engine == nil { start() }
    }
    /// 0 is the calm take and 1 the full one; it goes between them in about a second.
    func set(energy: Double) { lock.withLock { energyGoal = Float(min(1, max(0, energy))) } }
    /// The speed of the music, as a hand moves a record: 1 its own, 0 stopped, back in negative. The effects keep theirs.
    /// At 1 every sample is the one of the file.
    func set(pace: Double) { lock.withLock { rateGoal = pace } }
    /// What the scene does to the music (`StageStyle.insert`); nil leaves every sample as it is.
    func set(insert: StageInsert?) { lock.withLock { change = insert } }
    /// By its name; one with variants, as `hover`, sounds in any of them.
    func effect(_ name: String, of track: StageTrack?, gain: Float = 1) {
        lock.withLock {
            guard masterGoal > 0, let track, let effects = takes[track]?.effects,
                  let samples = effects[name] ?? Self.variants(name, in: track.names).randomElement().flatMap({ effects[$0] }), !samples.isEmpty else { return }
            if voices.count > 11 { voices.removeFirst() }
            voices.append(Voice(samples: samples, gain: gain, entrance: name == "open"))
        }
    }
    static func variants(_ name: String, in names: [String]) -> [String] {
        names.filter { $0.hasPrefix(name) && $0.count > name.count && $0.dropFirst(name.count).allSatisfy(\.isNumber) }
    }
    var on: Bool { lock.withLock { masterGoal > 0 } }
    @MainActor var playing: Bool { engine?.isRunning == true }
    /// The cursor of the trimmed stereo entrance, independent of any other voice or of the music's speed.
    var entrance: (seconds: Double, duration: Double)? {
        lock.withLock {
            guard masterGoal > 0, let voice = voices.last(where: { $0.entrance }) else { return nil }
            return (Double(voice.at) / (2 * Self.rate), Double(voice.samples.count) / (2 * Self.rate))
        }
    }
    /// An effect still sounds, and there is somewhere for it to sound.
    var busy: Bool { lock.withLock { masterGoal > 0 && !voices.isEmpty } }
    @MainActor func stop() { engine?.stop(); engine = nil }

    /// What sounds now, for the drawing: false when nothing does.
    @MainActor func read(into frame: StageFrame, seconds: Double) -> Bool {
        guard engine != nil else { return false }
        var signal = [Float](repeating: 0, count: Self.listen), now = 0.0
        let sounding = lock.withLock { () -> Bool in
            guard let playing = music.last, master >= 0.01 else { return false }
            for i in 0..<Self.listen { signal[i] = heard[(heardAt + i) % Self.listen] / master }
            now = (Double(playing.at) / Self.rate / playing.take.track.beat).rounded(.down)
            return true
        }
        guard sounding else { return false }
        let bands = StagePace.bands(StagePace.spectrum(signal))
        for i in bands.indices { frame.bands[i] = StagePace.ease(frame.bands[i], bands[i], seconds, bands[i] > frame.bands[i] ? 0.02 : 0.11) }
        let loud = Double((signal.reduce(0) { $0 + $1 * $1 } / Float(Self.listen)).squareRoot())
        let level = min(1, max(0, (20 * log10(loud + 1e-9) + 42) / 36))
        frame.level = StagePace.ease(frame.level, level, seconds, level > frame.level ? 0.03 : 0.16)
        if now != lastBeat { lastBeat = now; frame.beat = 1 }
        return true
    }

    @MainActor private func start() {
        let made = AVAudioEngine()
        guard let format = AVAudioFormat(standardFormatWithSampleRate: Self.rate, channels: 2) else { return }
        made.attach(source(format))
        guard let source = made.attachedNodes.first(where: { $0 is AVAudioSourceNode }) else { return }
        made.connect(source, to: made.mainMixerNode, format: format)
        guard (try? made.start()) != nil else { return }
        engine = made
    }
    /// Outside the main actor: Core Audio calls the block on its own thread.
    private nonisolated func source(_ format: AVAudioFormat) -> AVAudioSourceNode {
        AVAudioSourceNode(format: format) { [weak self] _, _, count, list in
            let buffers = UnsafeMutableAudioBufferListPointer(list)
            guard buffers.count == 2, let left = buffers[0].mData?.assumingMemoryBound(to: Float.self),
                  let right = buffers[1].mData?.assumingMemoryBound(to: Float.self) else { return noErr }
            guard let self else { for i in 0..<Int(count) { left[i] = 0; right[i] = 0 }; return noErr }
            self.mix(left, right, Int(count))
            return noErr
        }
    }

    // For the tests, which have no device: the loudest of the next samples.
    func peak(_ count: Int) -> Float {
        var left = [Float](repeating: 0, count: count), right = left
        left.withUnsafeMutableBufferPointer { l in right.withUnsafeMutableBufferPointer { r in mix(l.baseAddress!, r.baseAddress!, count) } }
        return zip(left, right).reduce(0) { max($0, abs($1.0), abs($1.1)) }
    }
    func turnForTest() { lock.withLock { masterGoal = 0.62 } }

    private func mix(_ left: UnsafeMutablePointer<Float>, _ right: UnsafeMutablePointer<Float>, _ count: Int) {
        lock.lock()
        defer { lock.unlock() }
        for i in 0..<count {
            energy += (energyGoal - energy) * 0.00004
            master += (masterGoal - master) * 0.0004
            // About 5 ms: a hand sends 60 positions a second and the ear would hear the steps.
            rate = abs(rateGoal - rate) < 0.0005 ? rateGoal : rate + (rateGoal - rate) * 0.0045
            var l: Float = 0, r: Float = 0
            for m in music.indices {
                music[m].gain += ((music[m].leaving ? 0 : 1) - music[m].gain) * (music[m].leaving ? 0.00022 : 0.002)
                let take = music[m].take, at = music[m].at, gain = music[m].gain
                if rate != 1 {
                    // A record that barely turns barely sounds; still, it would leave the speaker pushed to one side.
                    let touch = gain * Float(min(1, abs(rate) * 4)), part = music[m].part
                    func near(_ by: Int) -> (Float, Float) { sample(take, StagePace.around(at + by, end: take.end, loop: take.loop)) }
                    let a = near(-1), b = near(0), c = near(1), d = near(2)
                    l += StagePace.between(a.0, b.0, c.0, d.0, part) * touch
                    r += StagePace.between(a.1, b.1, c.1, d.1, part) * touch
                    let next = part + rate, whole = next.rounded(.down)
                    music[m].part = next - whole
                    music[m].at = StagePace.around(at + Int(whole), end: take.end, loop: take.loop)
                    continue
                }
                music[m].part = 0
                var (a, b) = sample(take, at)
                // The last 20 ms before the jump lean on the music it jumps to.
                let near = take.end - at
                if near > 0, near <= 882, at >= take.loop {
                    let x = 1 - Float(near) / 882, (c, d) = sample(take, at - take.loop)
                    a += (c - a) * x; b += (d - b) * x
                }
                l += a * gain; r += b * gain
                music[m].at = at + 1 >= take.end ? at + 1 - take.loop : at + 1
            }
            change?(&l, &r)
            for v in voices.indices where voices[v].at + 1 < voices[v].samples.count {
                l += voices[v].samples[voices[v].at] * voices[v].gain
                r += voices[v].samples[voices[v].at + 1] * voices[v].gain
                voices[v].at += 2
            }
            l = Self.soft(l * master); r = Self.soft(r * master)
            left[i] = l; right[i] = r
            heard[heardAt] = (l + r) / 2
            heardAt = (heardAt + 1) % Self.listen
        }
        voices.removeAll { $0.at + 1 >= $0.samples.count }
        music.removeAll { $0.leaving && $0.gain < 0.001 }
    }
    /// The takes are exported equally loud: the calm one steps back and the full one forward, 7 dB apart.
    private func sample(_ take: Take, _ at: Int) -> (Float, Float) {
        let calm = (1 - energy) * 0.65, full = energy * 1.45, k = at * 2
        return (take.calm[k] * calm + take.full[k] * full, take.calm[k + 1] * calm + take.full[k + 1] * full)
    }
    /// Straight up to 0.8 and rounded above: two loud things together do not crackle.
    private static func soft(_ x: Float) -> Float {
        abs(x) < 0.8 ? x : (x < 0 ? -1 : 1) * (0.8 + 0.2 * tanh((abs(x) - 0.8) * 5))
    }
}
#endif
