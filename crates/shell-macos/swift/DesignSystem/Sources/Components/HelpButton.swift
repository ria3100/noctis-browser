// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// A longer explanation behind a muted "?" after a name: its tooltip is the text, and pressing it
/// (also with the keyboard or VoiceOver) shows the text in a popover, which Esc closes on its own.
public struct Help: Equatable, Sendable {
    /// What VoiceOver calls the button ("Help for <setting>").
    public let label: String
    public let text: String

    public init(label: String, text: String) {
        self.label = label
        self.text = text
    }
}

public struct HelpButton: View {
    let help: Help
    @State private var shown = false

    public init(_ help: Help) {
        self.help = help
    }

    public var body: some View {
        Button { shown.toggle() } label: {
            Image(systemName: "questionmark.circle")
                .font(TextRole.body.font())
                .foregroundStyle(ColorRole.secondaryText)
                .contentShape(Rectangle())
        }
        .buttonStyle(.borderless)
        .help(help.text)
        .accessibilityLabel(help.label)
        .popover(isPresented: $shown, arrowEdge: .bottom) {
            Text(help.text)
                .textRole(.caption)
                .foregroundStyle(ColorRole.text)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
                .frame(width: Sizing.helpText, alignment: .leading)
                .padding(Spacing.medium)
        }
    }
}
