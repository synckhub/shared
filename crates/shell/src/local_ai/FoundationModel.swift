import FoundationModels

// The Rust adapter owns the callback context until the terminal event. UTF-8
// passed to a callback is borrowed only for the duration of that call.
private enum Status: Int32 {
    case ready = 0, needsDownload, needsEnable, ineligible, oldSystem, unavailable
    case tooLong, refused, failed, cancelled
}

public typealias ModelCallback = @convention(c) (UnsafeMutableRawPointer, Int32, UnsafePointer<UInt8>?, Int) -> Void

private struct Callback: @unchecked Sendable {
    let context: UnsafeMutableRawPointer
    let callback: ModelCallback

    func snapshot(_ text: String) {
        guard !text.isEmpty else { return }
        var text = text
        text.withUTF8 { callback(context, Status.ready.rawValue, $0.baseAddress, $0.count) }
    }

    func finish(_ status: Status) {
        callback(context, status.rawValue, nil, 0)
    }
}

@_cdecl("local_model_availability")
public func availability() -> Int32 {
    guard #available(macOS 26.0, *) else { return Status.oldSystem.rawValue }
    // SystemLanguageModel is Apple's on-device model. The remote model uses
    // a separate type and is never referenced by this bridge.
    switch SystemLanguageModel.default.availability {
    case .available: return Status.ready.rawValue
    case .unavailable(.modelNotReady): return Status.needsDownload.rawValue
    case .unavailable(.appleIntelligenceNotEnabled): return Status.needsEnable.rawValue
    case .unavailable(.deviceNotEligible): return Status.ineligible.rawValue
    @unknown default: return Status.unavailable.rawValue
    }
}

@available(macOS 26.0, *)
@Generable
private struct Replacement {
    @Guide(description: "Only the replacement text for the selected passage")
    var text: String
}

@available(macOS 26.0, *)
private func generate(_ prompt: Prompt, rewrite: Bool, callback: Callback) async -> Status {
    let model = SystemLanguageModel.default
    do {
        try Task.checkCancellation()
        #if HAS_MODEL_TOKEN_COUNT
        if #available(macOS 27.0, *) {
            let input = try await model.tokenCount(for: prompt)
            let schema = rewrite ? try await model.tokenCount(for: Replacement.generationSchema) : 0
            // Leave room for chat framing and a response at least as long as
            // the source in a rewrite. The API also enforces its own limit.
            let response = rewrite ? max(512, input) : 512
            if input + schema + response + 128 > model.contextSize {
                return .tooLong
            }
        }
        #endif

        let session = LanguageModelSession(model: model)
        if rewrite {
            let stream = session.streamResponse(to: prompt, generating: Replacement.self)
            for try await snapshot in stream {
                try Task.checkCancellation()
                if let text = snapshot.content.text { callback.snapshot(text) }
            }
            callback.snapshot(try await stream.collect().content.text)
        } else {
            for try await snapshot in session.streamResponse(to: prompt) {
                try Task.checkCancellation()
                callback.snapshot(snapshot.content)
            }
        }
        return Task.isCancelled ? .cancelled : .ready
    } catch is CancellationError {
        return .cancelled
    } catch LanguageModelSession.GenerationError.exceededContextWindowSize {
        return .tooLong
    } catch LanguageModelSession.GenerationError.assetsUnavailable {
        return .needsDownload
    } catch LanguageModelSession.GenerationError.refusal,
            LanguageModelSession.GenerationError.guardrailViolation {
        return .refused
    } catch {
        #if HAS_MODEL_TOKEN_COUNT
        if #available(macOS 27.0, *), let error = error as? LanguageModelError,
           case .contextSizeExceeded = error { return .tooLong }
        #endif
        return .failed
    }
}

@_cdecl("local_model_start")
public func start(
    _ bytes: UnsafePointer<UInt8>, _ count: Int, _ rewrite: Bool,
    _ context: UnsafeMutableRawPointer, _ callback: ModelCallback
) -> UnsafeMutableRawPointer? {
    guard #available(macOS 26.0, *) else { return nil }
    // Copy before returning: the supplied buffer belongs to Rust.
    let prompt = String(decoding: UnsafeBufferPointer(start: bytes, count: count), as: UTF8.self)
    let callback = Callback(context: context, callback: callback)
    let task: Task<Void, Never> = Task.detached {
        let state = Status(rawValue: availability()) ?? .unavailable
        let result = state == .ready
            ? await generate(Prompt(prompt), rewrite: rewrite, callback: callback)
            : state
        callback.finish(result)
    }
    return Unmanaged.passRetained(Job(task)).toOpaque()
}

private final class Job {
    let task: Task<Void, Never>
    init(_ task: Task<Void, Never>) { self.task = task }
}

@_cdecl("local_model_cancel_and_release")
public func cancelAndRelease(_ handle: UnsafeMutableRawPointer) {
    Unmanaged<Job>.fromOpaque(handle).takeRetainedValue().task.cancel()
}
