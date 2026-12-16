// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// 端末の中の言語モデル（Apple Intelligence の FoundationModels）を Rust から使うための橋渡し。
// FoundationModels の API は Swift 専用なので、ここで C の関数として出す（Rust 側は src/assistant.rs）。
// 文章は端末の中で扱い、外へ送らない。

import Foundation
import FoundationModels

/// 答えが出たときに呼ぶ関数（メインスレッドで呼ぶ）。文字列は呼び出しの間だけ有効
public typealias NoctisAssistantDone = @convention(c) (UnsafeMutableRawPointer?, Int32, UnsafePointer<CChar>?) -> Void

/// 使えるか。0: 使える、1: この Mac では使えない、2: Apple Intelligence が切ってある、3: モデルの準備中、4: そのほか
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

/// instructions（役割の指示）のもとで prompt に答え、終わったら done を呼ぶ（status 0 が成功、1 が失敗でメッセージ）
@_cdecl("noctis_assistant_respond")
public func noctisAssistantRespond(
    _ instructions: UnsafePointer<CChar>,
    _ prompt: UnsafePointer<CChar>,
    _ context: UnsafeMutableRawPointer?,
    _ done: NoctisAssistantDone
) {
    let instructions = String(cString: instructions)
    let prompt = String(cString: prompt)
    // context は呼び出し側のポインタで、Sendable にできないので数値にして渡す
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
