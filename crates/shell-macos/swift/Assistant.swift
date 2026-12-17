// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Exposes the on-device FoundationModels API (Swift-only) as C functions for src/assistant.rs.
// Text never leaves the device.

import Foundation
import FoundationModels

/// Called on the main thread; the string is valid only during the call.
public typealias NoctisAssistantDone = @convention(c) (UnsafeMutableRawPointer?, Int32, UnsafePointer<CChar>?) -> Void

/// 0: available, 1: device not eligible, 2: Apple Intelligence disabled, 3: model not ready, 4: other.
@_cdecl("noctis_assistant_availability")
public func noctisAssistantAvailability() -> Int32 {
    switch SystemLanguageModel.default.availability {
    case .available:
        return 0
    case .unavailable(.deviceNotEligible):
        return 1
    case .unavailable(.appleIntelligenceNotEnabled):
        return 2
    case .unavailable(.modelNotReady):
        return 3
    default:
        return 4
    }
}

/// Answers `prompt` under `instructions`, then calls `done` (status 0: success, 1: failure with message).
@_cdecl("noctis_assistant_respond")
public func noctisAssistantRespond(
    _ instructions: UnsafePointer<CChar>,
    _ prompt: UnsafePointer<CChar>,
    _ context: UnsafeMutableRawPointer?,
    _ done: NoctisAssistantDone
) {
    let instructions = String(cString: instructions)
    let prompt = String(cString: prompt)
    // `context` is not Sendable, so pass it as an integer.
    let contextBits = UInt(bitPattern: context)
    Task.detached {
        var status: Int32 = 0
        var text = ""
        do {
            let session = LanguageModelSession(instructions: instructions)
            text = try await session.respond(to: prompt).content
        } catch {
            status = 1
            text = error.localizedDescription
        }
        let result = text
        let resultStatus = status
        DispatchQueue.main.async {
            result.withCString { done(UnsafeMutableRawPointer(bitPattern: contextBits), resultStatus, $0) }
        }
    }
}
