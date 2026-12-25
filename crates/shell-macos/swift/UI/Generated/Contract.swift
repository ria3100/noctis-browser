// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Generated from src/swift_ui/contract.rs by `cargo test`; do not edit.

import Foundation

nonisolated public struct LanguageChoice: Codable, Equatable, Sendable {
    public var code: String
    public var name: String

    public init(code: String, name: String) {
        self.code = code
        self.name = name
    }
}

nonisolated public struct GeneralSnapshot: Codable, Equatable, Sendable {
    public var isDefaultBrowser: Bool
    public var languageEditable: Bool
    public var chosenLanguage: String?
    public var languages: [LanguageChoice]
    public var restartNeeded: Bool
    public var closeWindowShortcut: Bool

    public init(isDefaultBrowser: Bool, languageEditable: Bool, chosenLanguage: String?, languages: [LanguageChoice], restartNeeded: Bool, closeWindowShortcut: Bool) {
        self.isDefaultBrowser = isDefaultBrowser
        self.languageEditable = languageEditable
        self.chosenLanguage = chosenLanguage
        self.languages = languages
        self.restartNeeded = restartNeeded
        self.closeWindowShortcut = closeWindowShortcut
    }
}

nonisolated public enum Action: Codable, Equatable, Sendable {
    case makeDefaultBrowser
    case setLanguage(code: String?)
    case restart
    case setCloseWindowShortcut(on: Bool)
    case showTour
    case answer(request: UInt64, choice: UInt32)
    case ping(sequence: UInt64)

    private enum CodingKeys: String, CodingKey {
        case type, choice, code, on, request, sequence
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "makeDefaultBrowser":
            self = .makeDefaultBrowser
        case "setLanguage":
            self = .setLanguage(code: try container.decodeIfPresent(String.self, forKey: .code))
        case "restart":
            self = .restart
        case "setCloseWindowShortcut":
            self = .setCloseWindowShortcut(on: try container.decode(Bool.self, forKey: .on))
        case "showTour":
            self = .showTour
        case "answer":
            self = .answer(request: try container.decode(UInt64.self, forKey: .request), choice: try container.decode(UInt32.self, forKey: .choice))
        case "ping":
            self = .ping(sequence: try container.decode(UInt64.self, forKey: .sequence))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .makeDefaultBrowser:
            try container.encode("makeDefaultBrowser", forKey: .type)
        case let .setLanguage(code):
            try container.encode("setLanguage", forKey: .type)
            try container.encodeIfPresent(code, forKey: .code)
        case .restart:
            try container.encode("restart", forKey: .type)
        case let .setCloseWindowShortcut(on):
            try container.encode("setCloseWindowShortcut", forKey: .type)
            try container.encode(on, forKey: .on)
        case .showTour:
            try container.encode("showTour", forKey: .type)
        case let .answer(request, choice):
            try container.encode("answer", forKey: .type)
            try container.encode(request, forKey: .request)
            try container.encode(choice, forKey: .choice)
        case let .ping(sequence):
            try container.encode("ping", forKey: .type)
            try container.encode(sequence, forKey: .sequence)
        }
    }
}
