// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// C bridge to Translation.framework, whose API is Swift-only (Rust side: src/translate.rs).
// Translation runs on device; text is never sent off the machine.

import Foundation
import NaturalLanguage
import Translation

/// Status codes shared with the Rust side.
private enum Status: Int32 {
    case ok = 0
    case notInstalled = 1
    case unsupported = 2
    case failed = 3
}

/// Called on the main thread when translation finishes.
/// The result array and error message are valid only for the duration of the call.
public typealias NoctisTranslateDone = @convention(c) (
    UnsafeMutableRawPointer?, Int32, UnsafePointer<UnsafePointer<CChar>?>?, Int, UnsafePointer<CChar>?
) -> Void

/// Free with `noctis_free_string`.
private func duplicate(_ string: String) -> UnsafeMutablePointer<CChar>? {
    strdup(string)
}

/// Translates `count` texts from `source` to `target`, then calls `done`.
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
    // `context` is not Sendable, so pass it across as an integer.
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

/// Returns the detected language ("en", "zh-Hans", ...), or NULL if unknown.
@_cdecl("noctis_detect_language")
public func noctisDetectLanguage(_ text: UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>? {
    let recognizer = NLLanguageRecognizer()
    recognizer.processString(String(cString: text))
    guard let language = recognizer.dominantLanguage, language != .undetermined else {
        return nil
    }
    return duplicate(language.rawValue)
}

@_cdecl("noctis_preferred_language")
public func noctisPreferredLanguage() -> UnsafeMutablePointer<CChar>? {
    let preferred = Locale.preferredLanguages.first ?? "en"
    return duplicate(Locale.Language(identifier: preferred).minimalIdentifier)
}

/// Whether two codes name the same language ("ja" == "ja-JP", "zh-Hans" != "zh-Hant").
@_cdecl("noctis_same_language")
public func noctisSameLanguage(_ a: UnsafePointer<CChar>, _ b: UnsafePointer<CChar>) -> Bool {
    // Fill in the implied script (e.g. Jpan for ja) before comparing.
    let full = { (code: UnsafePointer<CChar>) in
        Locale.Language(identifier: Locale.Language(identifier: String(cString: code)).maximalIdentifier)
    }
    let (a, b) = (full(a), full(b))
    return a.languageCode == b.languageCode && a.script == b.script
}

@_cdecl("noctis_language_name")
public func noctisLanguageName(_ code: UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>? {
    let code = String(cString: code)
    return duplicate(Locale.current.localizedString(forIdentifier: code) ?? code)
}

/// Frees a string returned by this file's functions.
@_cdecl("noctis_free_string")
public func noctisFreeString(_ string: UnsafeMutablePointer<CChar>?) {
    free(string)
}
