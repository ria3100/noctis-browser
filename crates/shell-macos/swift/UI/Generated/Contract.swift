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

nonisolated public enum Command: Codable, Equatable, Sendable {
    case closeTerminal(terminal: UInt64)
    case reopenClosedTerminal(closed: UInt64)
    case runRecipe(recipe: String)
    case editRecipe(recipe: String)
    case deleteRecipe(recipe: String)
    case editQuickPrompt(prompt: String)
    case deleteQuickPrompt(prompt: String)
    case moveQuickPrompt(prompt: String, up: Bool)
    case registerAgentClient(client: String)
    case unregisterAgentClient(client: String)
    case showAgentClientContent(client: String)
    case revealAgentClientConfig(client: String)
    case revokeAgentClient(client: String, space: String)
    case resetSiteZoom(host: String)
    case newTab
    case showRecipeSettings
    case performExtensionAction(id: String)
    case toggleExtensionPinned(id: String)
    case allowExtensionOnSite(id: String, host: String)
    case newSpace(space: String?)
    case switchToSpace(space: String)
    case selectAdjacentSpace(next: Bool)
    case newTabInSpace(space: String?)
    case newFolderInSpace(space: String?)
    case editSpace(space: String?)
    case deleteSpace(space: String?)
    case showWorkingFolder(space: String?)
    case moveSpace(space: String?, up: Bool)
    case toggleAllSpaces(space: String?)
    case editProfile(space: String?)
    case deleteProfile(space: String?)

    private enum CodingKeys: String, CodingKey {
        case type, client, closed, host, id, next, prompt, recipe, space, terminal, up
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .type) {
        case "closeTerminal":
            self = .closeTerminal(terminal: try container.decode(UInt64.self, forKey: .terminal))
        case "reopenClosedTerminal":
            self = .reopenClosedTerminal(closed: try container.decode(UInt64.self, forKey: .closed))
        case "runRecipe":
            self = .runRecipe(recipe: try container.decode(String.self, forKey: .recipe))
        case "editRecipe":
            self = .editRecipe(recipe: try container.decode(String.self, forKey: .recipe))
        case "deleteRecipe":
            self = .deleteRecipe(recipe: try container.decode(String.self, forKey: .recipe))
        case "editQuickPrompt":
            self = .editQuickPrompt(prompt: try container.decode(String.self, forKey: .prompt))
        case "deleteQuickPrompt":
            self = .deleteQuickPrompt(prompt: try container.decode(String.self, forKey: .prompt))
        case "moveQuickPrompt":
            self = .moveQuickPrompt(prompt: try container.decode(String.self, forKey: .prompt), up: try container.decode(Bool.self, forKey: .up))
        case "registerAgentClient":
            self = .registerAgentClient(client: try container.decode(String.self, forKey: .client))
        case "unregisterAgentClient":
            self = .unregisterAgentClient(client: try container.decode(String.self, forKey: .client))
        case "showAgentClientContent":
            self = .showAgentClientContent(client: try container.decode(String.self, forKey: .client))
        case "revealAgentClientConfig":
            self = .revealAgentClientConfig(client: try container.decode(String.self, forKey: .client))
        case "revokeAgentClient":
            self = .revokeAgentClient(client: try container.decode(String.self, forKey: .client), space: try container.decode(String.self, forKey: .space))
        case "resetSiteZoom":
            self = .resetSiteZoom(host: try container.decode(String.self, forKey: .host))
        case "newTab":
            self = .newTab
        case "showRecipeSettings":
            self = .showRecipeSettings
        case "performExtensionAction":
            self = .performExtensionAction(id: try container.decode(String.self, forKey: .id))
        case "toggleExtensionPinned":
            self = .toggleExtensionPinned(id: try container.decode(String.self, forKey: .id))
        case "allowExtensionOnSite":
            self = .allowExtensionOnSite(id: try container.decode(String.self, forKey: .id), host: try container.decode(String.self, forKey: .host))
        case "newSpace":
            self = .newSpace(space: try container.decodeIfPresent(String.self, forKey: .space))
        case "switchToSpace":
            self = .switchToSpace(space: try container.decode(String.self, forKey: .space))
        case "selectAdjacentSpace":
            self = .selectAdjacentSpace(next: try container.decode(Bool.self, forKey: .next))
        case "newTabInSpace":
            self = .newTabInSpace(space: try container.decodeIfPresent(String.self, forKey: .space))
        case "newFolderInSpace":
            self = .newFolderInSpace(space: try container.decodeIfPresent(String.self, forKey: .space))
        case "editSpace":
            self = .editSpace(space: try container.decodeIfPresent(String.self, forKey: .space))
        case "deleteSpace":
            self = .deleteSpace(space: try container.decodeIfPresent(String.self, forKey: .space))
        case "showWorkingFolder":
            self = .showWorkingFolder(space: try container.decodeIfPresent(String.self, forKey: .space))
        case "moveSpace":
            self = .moveSpace(space: try container.decodeIfPresent(String.self, forKey: .space), up: try container.decode(Bool.self, forKey: .up))
        case "toggleAllSpaces":
            self = .toggleAllSpaces(space: try container.decodeIfPresent(String.self, forKey: .space))
        case "editProfile":
            self = .editProfile(space: try container.decodeIfPresent(String.self, forKey: .space))
        case "deleteProfile":
            self = .deleteProfile(space: try container.decodeIfPresent(String.self, forKey: .space))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: container, debugDescription: "unknown \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .closeTerminal(terminal):
            try container.encode("closeTerminal", forKey: .type)
            try container.encode(terminal, forKey: .terminal)
        case let .reopenClosedTerminal(closed):
            try container.encode("reopenClosedTerminal", forKey: .type)
            try container.encode(closed, forKey: .closed)
        case let .runRecipe(recipe):
            try container.encode("runRecipe", forKey: .type)
            try container.encode(recipe, forKey: .recipe)
        case let .editRecipe(recipe):
            try container.encode("editRecipe", forKey: .type)
            try container.encode(recipe, forKey: .recipe)
        case let .deleteRecipe(recipe):
            try container.encode("deleteRecipe", forKey: .type)
            try container.encode(recipe, forKey: .recipe)
        case let .editQuickPrompt(prompt):
            try container.encode("editQuickPrompt", forKey: .type)
            try container.encode(prompt, forKey: .prompt)
        case let .deleteQuickPrompt(prompt):
            try container.encode("deleteQuickPrompt", forKey: .type)
            try container.encode(prompt, forKey: .prompt)
        case let .moveQuickPrompt(prompt, up):
            try container.encode("moveQuickPrompt", forKey: .type)
            try container.encode(prompt, forKey: .prompt)
            try container.encode(up, forKey: .up)
        case let .registerAgentClient(client):
            try container.encode("registerAgentClient", forKey: .type)
            try container.encode(client, forKey: .client)
        case let .unregisterAgentClient(client):
            try container.encode("unregisterAgentClient", forKey: .type)
            try container.encode(client, forKey: .client)
        case let .showAgentClientContent(client):
            try container.encode("showAgentClientContent", forKey: .type)
            try container.encode(client, forKey: .client)
        case let .revealAgentClientConfig(client):
            try container.encode("revealAgentClientConfig", forKey: .type)
            try container.encode(client, forKey: .client)
        case let .revokeAgentClient(client, space):
            try container.encode("revokeAgentClient", forKey: .type)
            try container.encode(client, forKey: .client)
            try container.encode(space, forKey: .space)
        case let .resetSiteZoom(host):
            try container.encode("resetSiteZoom", forKey: .type)
            try container.encode(host, forKey: .host)
        case .newTab:
            try container.encode("newTab", forKey: .type)
        case .showRecipeSettings:
            try container.encode("showRecipeSettings", forKey: .type)
        case let .performExtensionAction(id):
            try container.encode("performExtensionAction", forKey: .type)
            try container.encode(id, forKey: .id)
        case let .toggleExtensionPinned(id):
            try container.encode("toggleExtensionPinned", forKey: .type)
            try container.encode(id, forKey: .id)
        case let .allowExtensionOnSite(id, host):
            try container.encode("allowExtensionOnSite", forKey: .type)
            try container.encode(id, forKey: .id)
            try container.encode(host, forKey: .host)
        case let .newSpace(space):
            try container.encode("newSpace", forKey: .type)
            try container.encodeIfPresent(space, forKey: .space)
        case let .switchToSpace(space):
            try container.encode("switchToSpace", forKey: .type)
            try container.encode(space, forKey: .space)
        case let .selectAdjacentSpace(next):
            try container.encode("selectAdjacentSpace", forKey: .type)
            try container.encode(next, forKey: .next)
        case let .newTabInSpace(space):
            try container.encode("newTabInSpace", forKey: .type)
            try container.encodeIfPresent(space, forKey: .space)
        case let .newFolderInSpace(space):
            try container.encode("newFolderInSpace", forKey: .type)
            try container.encodeIfPresent(space, forKey: .space)
        case let .editSpace(space):
            try container.encode("editSpace", forKey: .type)
            try container.encodeIfPresent(space, forKey: .space)
        case let .deleteSpace(space):
            try container.encode("deleteSpace", forKey: .type)
            try container.encodeIfPresent(space, forKey: .space)
        case let .showWorkingFolder(space):
            try container.encode("showWorkingFolder", forKey: .type)
            try container.encodeIfPresent(space, forKey: .space)
        case let .moveSpace(space, up):
            try container.encode("moveSpace", forKey: .type)
            try container.encodeIfPresent(space, forKey: .space)
            try container.encode(up, forKey: .up)
        case let .toggleAllSpaces(space):
            try container.encode("toggleAllSpaces", forKey: .type)
            try container.encodeIfPresent(space, forKey: .space)
        case let .editProfile(space):
            try container.encode("editProfile", forKey: .type)
            try container.encodeIfPresent(space, forKey: .space)
        case let .deleteProfile(space):
            try container.encode("deleteProfile", forKey: .type)
            try container.encodeIfPresent(space, forKey: .space)
        }
    }
}

nonisolated public enum Action: Codable, Equatable, Sendable {
    case makeDefaultBrowser
    case setLanguage(code: String?)
    case restart
    case setCloseWindowShortcut(on: Bool)
    case showTour
    case run(command: Command)
    case answer(request: UInt64, choice: UInt32)
    case ping(sequence: UInt64)

    private enum CodingKeys: String, CodingKey {
        case type, choice, code, command, on, request, sequence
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
        case "run":
            self = .run(command: try container.decode(Command.self, forKey: .command))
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
        case let .run(command):
            try container.encode("run", forKey: .type)
            try container.encode(command, forKey: .command)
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
