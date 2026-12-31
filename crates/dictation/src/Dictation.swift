import AVFAudio
import Foundation
import Speech

// The engines of macOS: the one that came with macOS 26 and, on an older Mac or
// for a language that it lacks, the one before it. The Rust side owns the
// callback context until the last event of a call. UTF-8 passed to a callback is
// borrowed only for the duration of that call.
private enum Event: Int32 {
    case ready = 0, hypothesis, phrase
    // Each of these is the last one.
    case finished, downloading, unavailable, denied, off, failed
}

public typealias SpeechCallback = @convention(c) (UnsafeMutableRawPointer, Int32, UnsafePointer<UInt8>?, Int) -> Void

private struct Listener: @unchecked Sendable {
    let context: UnsafeMutableRawPointer
    let callback: SpeechCallback

    func hear(_ event: Event, _ text: String = "") {
        var text = text
        text.withUTF8 { callback(context, event.rawValue, $0.baseAddress, $0.count) }
    }
}

private func locale(_ bytes: UnsafePointer<UInt8>, _ count: Int) -> Locale {
    let tag = String(decoding: UnsafeBufferPointer(start: bytes, count: count), as: UTF8.self)
    // Without a tag it is the language of the system. `Locale.current` is that
    // of the app, which has English alone.
    return Locale(identifier: tag.isEmpty ? Locale.preferredLanguages.first ?? "en-US" : tag)
}

@available(macOS 26.0, *)
private func transcriber(_ locale: Locale) -> SpeechTranscriber {
    // The words come while they are spoken. Without its fast results the first
    // ones take four seconds.
    SpeechTranscriber(locale: locale, preset: .progressiveTranscription)
}

@available(macOS 26.0, *)
private func supported(_ locale: Locale) async -> Locale? {
    guard SpeechTranscriber.isAvailable else { return nil }
    return await SpeechTranscriber.supportedLocale(equivalentTo: locale)
}

/// The languages that macOS is downloading for this app. They go on without
/// the session that asked for them.
@available(macOS 26.0, *)
private actor Downloads {
    static let shared = Downloads()
    private var running: Set<String> = []
    private var failed: [String: String] = [:]

    static func needs(_ locale: Locale) async -> Bool {
        let tag = locale.identifier(.bcp47)
        return await !SpeechTranscriber.installedLocales.contains { $0.identifier(.bcp47) == tag }
    }

    /// Says why the last download failed, once.
    func start(_ locale: Locale) -> String? {
        let tag = locale.identifier(.bcp47)
        let failure = failed.removeValue(forKey: tag)
        if running.insert(tag).inserted {
            Task {
                do {
                    // An app may keep only so many.
                    let kept = await AssetInventory.reservedLocales
                    if kept.count >= AssetInventory.maximumReservedLocales, let first = kept.first {
                        _ = await AssetInventory.release(reservedLocale: first)
                    }
                    let modules = [transcriber(locale)]
                    try await AssetInventory.assetInstallationRequest(supporting: modules)?
                        .downloadAndInstall()
                } catch {
                    failed[tag] = error.localizedDescription
                }
                running.remove(tag)
            }
        }
        return failure
    }
}

/// Says the last event, and with it why it failed.
@available(macOS 26.0, *)
private func transcribe(
    _ locale: Locale, _ audio: AsyncStream<Said>, _ listener: Listener
) async throws -> (Event, String) {
    if await Downloads.needs(locale) {
        guard let failure = await Downloads.shared.start(locale) else {
            return (.downloading, "")
        }
        return (.failed, failure)
    }
    let transcriber = transcriber(locale)
    let analyzer = SpeechAnalyzer(modules: [transcriber])
    try await analyzer.prepareToAnalyze(in: format)
    listener.hear(.ready)
    async let heard: Void = {
        for try await result in transcriber.results {
            listener.hear(result.isFinal ? .phrase : .hypothesis, String(result.text.characters))
        }
    }()
    if let end = try await analyzer.analyzeSequence(audio.map { AnalyzerInput(buffer: $0.buffer) }) {
        try await analyzer.finalizeAndFinish(through: end)
    } else {
        await analyzer.cancelAndFinishNow()
    }
    try await heard
    return (.finished, "")
}

/// What the microphone gives, which the engine takes as it is.
private let format = AVAudioFormat(
    commonFormat: .pcmFormatInt16, sampleRate: 16_000, channels: 1, interleaved: false)!

private struct Said: @unchecked Sendable {
    let buffer: AVAudioPCMBuffer
}

private struct Heard: Sendable {
    let text: String
    let isFinal: Bool
    let endsUtterance: Bool
}

/// The engine before macOS 26, which the person has to allow. It never sends
/// what is said to Apple.
private func transcribeBefore26(
    _ wanted: Locale, _ audio: AsyncStream<Said>, _ listener: Listener
) async throws -> (Event, String) {
    // Without this text in the app, asking to be allowed ends the app.
    guard Bundle.main.object(forInfoDictionaryKey: "NSSpeechRecognitionUsageDescription") != nil,
        let recognizer = SFSpeechRecognizer(locale: wanted),
        recognizer.isAvailable, recognizer.supportsOnDeviceRecognition
    else { return (.unavailable, "") }
    let allowed = await withCheckedContinuation { answer in
        SFSpeechRecognizer.requestAuthorization { answer.resume(returning: $0) }
    }
    guard allowed == .authorized else { return (.denied, "") }

    let request = SFSpeechAudioBufferRecognitionRequest()
    request.requiresOnDeviceRecognition = true
    if #available(macOS 13.0, *) { request.addsPunctuation = true }
    let (results, tells) = AsyncThrowingStream<Heard, any Error>.makeStream()
    let task = recognizer.recognitionTask(with: request) { result, error in
        if let result {
            tells.yield(
                Heard(
                    text: result.bestTranscription.formattedString, isFinal: result.isFinal,
                    endsUtterance: result.speechRecognitionMetadata != nil))
        }
        if let error { tells.finish(throwing: error) }
    }
    defer { task.cancel() }
    listener.hear(.ready)
    let hears = Request(request: request)
    async let _: Void = {
        for await said in audio { hears.request.append(said.buffer) }
        hears.request.endAudio()
    }()

    var phrases = Phrases()
    do {
        for try await heard in results {
            // Some versions of macOS start over after a pause, without what they
            // had heard. That is a phrase then.
            if let dropped = phrases.dropped(by: heard.text) { listener.hear(.phrase, dropped) }
            if heard.isFinal {
                if !heard.text.isEmpty { listener.hear(.phrase, phrases.keep(heard.text)) }
                return (.finished, "")
            }
            phrases.open = heard.text
            phrases.utterance = heard.endsUtterance ? heard.text : nil
            listener.hear(.hypothesis, phrases.joined(heard.text))
        }
    } catch let error as NSError {
        switch (error.domain, error.code) {
        case ("kAFAssistantErrorDomain", 1110):
            // Nothing more was said.
            if !phrases.open.isEmpty { listener.hear(.phrase, phrases.keep(phrases.open)) }
            return (.finished, "")
        case ("kLSRErrorDomain", 201):
            return (.off, "")
        default:
            throw error
        }
    }
    return (.finished, "")
}

private struct Request: @unchecked Sendable {
    let request: SFSpeechAudioBufferRecognitionRequest
}

/// Adapted from the speech recognizer of gpui-component (Apache-2.0).
private struct Phrases {
    /// What is not a phrase yet.
    var open = ""
    /// The same, if a pause came after it.
    var utterance: String?
    private var last: Character?

    /// What was said before a pause, if `text` no longer has it. One that goes on
    /// may still change some words of it.
    mutating func dropped(by text: String) -> String? {
        guard let utterance else { return nil }
        self.utterance = nil
        let common = zip(utterance, text).prefix { $0 == $1 }.count
        return common * 2 < utterance.count ? keep(utterance) : nil
    }

    mutating func keep(_ text: String) -> String {
        let phrase = joined(text)
        last = text.last
        open = ""
        return phrase
    }

    /// With the space that it needs after the phrase before it.
    func joined(_ text: String) -> String {
        guard let last, let first = text.first, !last.isWhitespace, !first.isWhitespace,
            !",.?!;:)".contains(first), !Self.isUnspaced(last), !Self.isUnspaced(first)
        else { return text }
        return " " + text
    }

    /// Chinese and Japanese have no spaces between words.
    private static func isUnspaced(_ one: Character) -> Bool {
        switch one.unicodeScalars.first!.value {
        case 0x3000...0x30FF, 0x3400...0x4DBF, 0x4E00...0x9FFF, 0xF900...0xFAFF, 0xFF00...0xFFEF:
            return true
        default: return false
        }
    }
}

private func listen(
    _ locale: Locale, _ audio: AsyncStream<Said>, _ listener: Listener
) async throws -> (Event, String) {
    if #available(macOS 26.0, *), let own = await supported(locale) {
        return try await transcribe(own, audio, listener)
    }
    return try await transcribeBefore26(locale, audio, listener)
}

private final class Session {
    /// Holds what is said until an engine listens.
    let audio: AsyncStream<Said>.Continuation
    let task: Task<Void, Never>

    init(_ locale: Locale, _ listener: Listener) {
        let (stream, audio) = AsyncStream<Said>.makeStream()
        self.audio = audio
        task = Task.detached(priority: .userInitiated) {
            do {
                let (last, text) = try await listen(locale, stream, listener)
                listener.hear(last, text)
            } catch is CancellationError {
                // Also when nothing was said.
                listener.hear(.finished)
            } catch {
                listener.hear(.failed, error.localizedDescription)
            }
        }
    }
}

@_cdecl("dictation_start")
public func dictationStart(
    _ tag: UnsafePointer<UInt8>, _ count: Int,
    _ context: UnsafeMutableRawPointer, _ callback: SpeechCallback
) -> UnsafeMutableRawPointer {
    let listener = Listener(context: context, callback: callback)
    return Unmanaged.passRetained(Session(locale(tag, count), listener)).toOpaque()
}

@_cdecl("dictation_push")
public func dictationPush(
    _ handle: UnsafeMutableRawPointer, _ samples: UnsafePointer<Int16>, _ count: Int
) {
    guard count > 0,
        let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(count))
    else { return }
    buffer.frameLength = AVAudioFrameCount(count)
    buffer.int16ChannelData![0].update(from: samples, count: count)
    Unmanaged<Session>.fromOpaque(handle).takeUnretainedValue().audio.yield(Said(buffer: buffer))
}

@_cdecl("dictation_finish")
public func dictationFinish(_ handle: UnsafeMutableRawPointer) {
    Unmanaged<Session>.fromOpaque(handle).takeUnretainedValue().audio.finish()
}

@_cdecl("dictation_cancel_and_release")
public func dictationCancelAndRelease(_ handle: UnsafeMutableRawPointer) {
    Unmanaged<Session>.fromOpaque(handle).takeRetainedValue().task.cancel()
}

/// Downloads the language, unless this Mac has it.
@_cdecl("dictation_prepare")
public func dictationPrepare(_ tag: UnsafePointer<UInt8>, _ count: Int) {
    guard #available(macOS 26.0, *) else { return }
    let wanted = locale(tag, count)
    Task.detached {
        guard let locale = await supported(wanted), await Downloads.needs(locale) else { return }
        _ = await Downloads.shared.start(locale)
    }
}

private func bare(_ identifier: String) -> Substring {
    identifier.prefix { $0 != "-" && $0 != "_" }
}

/// Every language of both engines as a phrase with its tag, a tab and its name.
@_cdecl("dictation_languages")
public func dictationLanguages(_ context: UnsafeMutableRawPointer, _ callback: SpeechCallback) {
    let listener = Listener(context: context, callback: callback)
    Task.detached {
        var locales: [Locale] = []
        if #available(macOS 26.0, *), SpeechTranscriber.isAvailable {
            locales = await SpeechTranscriber.supportedLocales
        }
        let known = Set(locales.map { bare($0.identifier) })
        locales += SFSpeechRecognizer.supportedLocales().filter {
            !known.contains(bare($0.identifier))
                && SFSpeechRecognizer(locale: $0)?.supportsOnDeviceRecognition == true
        }
        for locale in locales {
            let tag = locale.identifier.replacingOccurrences(of: "_", with: "-")
            let name = Locale.current.localizedString(forIdentifier: locale.identifier) ?? tag
            listener.hear(.phrase, "\(tag)\t\(name)")
        }
        listener.hear(.finished)
    }
}
