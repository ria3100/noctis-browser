// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// macOS の翻訳（Translation.framework）を Rust から使うための橋渡し。
// Translation の API は Swift 専用なので、ここで C の関数として出す（Rust 側は src/translate.rs）。
// 翻訳は端末の中で行い、文章を外へ送らない。

import Foundation
import NaturalLanguage
import Translation

/// 翻訳の結果
private enum Status: Int32 {
    case ok = 0
    /// 言語のデータがダウンロードされていない
    case notInstalled = 1
    /// この言語の組み合わせは翻訳できない
    case unsupported = 2
    /// 翻訳に失敗した
    case failed = 3
}

/// 翻訳が終わったときに呼ぶ関数（メインスレッドで呼ぶ）。
/// 訳文の配列と、失敗したときのメッセージは、呼び出しの間だけ有効
public typealias NoctisTranslateDone = @convention(c) (
    UnsafeMutableRawPointer?, Int32, UnsafePointer<UnsafePointer<CChar>?>?, Int, UnsafePointer<CChar>?
) -> Void

/// C の文字列の複製を返す（noctis_free_string で解放する）
private func duplicate(_ string: String) -> UnsafeMutablePointer<CChar>? {
    strdup(string)
}

/// texts（count 個）を source から target へ訳し、終わったら done を呼ぶ
@_cdecl("noctis_translate")
public func noctisTranslate(
    _ texts: UnsafePointer<UnsafePointer<CChar>?>,
    _ count: Int,
    _ source: UnsafePointer<CChar>,
    _ target: UnsafePointer<CChar>,
    _ context: UnsafeMutableRawPointer?,
    _ done: NoctisTranslateDone
) {
    let strings = (0..<count).map { texts[$0].map { String(cString: $0) } ?? "" }
    let source = Locale.Language(identifier: String(cString: source))
    let target = Locale.Language(identifier: String(cString: target))
    // context は呼び出し側のポインタで、Sendable にできないので数値にして渡す
    let contextBits = UInt(bitPattern: context)
    Task.detached {
        let (status, results, message) = await translate(strings, from: source, to: target)
        DispatchQueue.main.async {
            let context = UnsafeMutableRawPointer(bitPattern: contextBits)
            let pointers = results.map { UnsafePointer(strdup($0)) }
            defer { pointers.forEach { free(UnsafeMutableRawPointer(mutating: $0)) } }
            pointers.withUnsafeBufferPointer { buffer in
                message.withCString { message in
                    done(context, status.rawValue, buffer.baseAddress, buffer.count, message)
                }
            }
        }
    }
}

private func translate(
    _ texts: [String], from source: Locale.Language, to target: Locale.Language
) async -> (Status, [String], String) {
    switch await LanguageAvailability().status(from: source, to: target) {
    case .installed:
        break
    case .supported:
        return (.notInstalled, [], "")
    case .unsupported:
        return (.unsupported, [], "")
    @unknown default:
        return (.unsupported, [], "")
    }
    do {
        let session = TranslationSession(installedSource: source, target: target)
        let requests = texts.enumerated().map {
            TranslationSession.Request(sourceText: $0.element, clientIdentifier: String($0.offset))
        }
        var translated = texts
        for response in try await session.translations(from: requests) {
            if let index = response.clientIdentifier.flatMap(Int.init), translated.indices.contains(index) {
                translated[index] = response.targetText
            }
        }
        return (.ok, translated, "")
    } catch {
        return (.failed, [], error.localizedDescription)
    }
}

/// 文章の言語（"en"、"zh-Hans" など）を返す。分からなければ NULL
@_cdecl("noctis_detect_language")
public func noctisDetectLanguage(_ text: UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>? {
    let recognizer = NLLanguageRecognizer()
    recognizer.processString(String(cString: text))
    guard let language = recognizer.dominantLanguage, language != .undetermined else {
        return nil
    }
    return duplicate(language.rawValue)
}

/// 訳す先の言語（macOS の優先する言語。"ja" など）を返す
@_cdecl("noctis_preferred_language")
public func noctisPreferredLanguage() -> UnsafeMutablePointer<CChar>? {
    let preferred = Locale.preferredLanguages.first ?? "en"
    return duplicate(Locale.Language(identifier: preferred).minimalIdentifier)
}

/// 2 つの言語が同じか（"ja" と "ja-JP" は同じ。"zh-Hans" と "zh-Hant" は違う）
@_cdecl("noctis_same_language")
public func noctisSameLanguage(_ a: UnsafePointer<CChar>, _ b: UnsafePointer<CChar>) -> Bool {
    // 省略された文字体系（ja なら Jpan）も補ってから比べる
    let full = { (code: UnsafePointer<CChar>) in
        Locale.Language(identifier: Locale.Language(identifier: String(cString: code)).maximalIdentifier)
    }
    let (a, b) = (full(a), full(b))
    return a.languageCode == b.languageCode && a.script == b.script
}

/// 言語の名前（"英語" など。今の言語で）を返す
@_cdecl("noctis_language_name")
public func noctisLanguageName(_ code: UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>? {
    let code = String(cString: code)
    return duplicate(Locale.current.localizedString(forIdentifier: code) ?? code)
}

/// このファイルの関数が返した文字列を解放する
@_cdecl("noctis_free_string")
public func noctisFreeString(_ string: UnsafeMutablePointer<CChar>?) {
    free(string)
}
