// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// A form row: the setting's name (and a short description when it adds something) on the leading
/// side, its control at the trailing edge. A longer explanation goes behind a `HelpButton` after
/// the name. VoiceOver reads the name as the control's label.
/// Rows have no hover fill; they are not clickable themselves.
public struct SettingsRow<Control: View>: View {
    let title: String
    let description: String?
    let help: Help?
    let control: Control

    public init(_ title: String, description: String? = nil, help: Help? = nil, @ViewBuilder control: () -> Control) {
        self.title = title
        self.description = description
        self.help = help
        self.control = control()
    }

    public var body: some View {
        LabeledContent {
            control
        } label: {
            VStack(alignment: .leading, spacing: Spacing.tight) {
                HStack(alignment: .firstTextBaseline, spacing: Spacing.small) {
                    Text(title)
                        .textRole(.body)
                        .foregroundStyle(ColorRole.text)
                    if let help {
                        HelpButton(help)
                    }
                }
                if let description {
                    Text(description)
                        .textRole(.caption)
                        .foregroundStyle(ColorRole.secondaryText)
                }
            }
        }
        .labeledContentStyle(SettingsRowStyle())
    }
}

private struct SettingsRowStyle: LabeledContentStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(alignment: .center, spacing: Spacing.large) {
            configuration.label
                .frame(maxWidth: .infinity, alignment: .leading)
            configuration.content
                .labelsHidden()
                .fixedSize()
        }
        .padding(.vertical, Spacing.medium)
        .padding(.horizontal, Spacing.large)
    }
}
