// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// A short label beside something: a count, a status. Neutral badges are monochrome; a status
/// badge adds its symbol in the role's color, so it does not rest on color alone.
public struct Badge: View {
    public enum Role: CaseIterable, Sendable {
        case neutral, success, warning, danger

        var symbol: String? {
            switch self {
            case .neutral: nil
            case .success: "checkmark.circle.fill"
            case .warning: "exclamationmark.triangle.fill"
            case .danger: "xmark.octagon.fill"
            }
        }

        var color: Color {
            switch self {
            case .neutral: ColorRole.secondaryText
            case .success: ColorRole.success
            case .warning: ColorRole.warning
            case .danger: ColorRole.danger
            }
        }
    }

    let text: String
    let role: Role

    public init(_ text: String, role: Role = .neutral) {
        self.text = text
        self.role = role
    }

    public var body: some View {
        HStack(spacing: Spacing.small) {
            if let symbol = role.symbol {
                Image(systemName: symbol)
                    .foregroundStyle(role.color)
                    .accessibilityHidden(true)
            }
            Text(text)
                .foregroundStyle(ColorRole.text)
                .lineLimit(1)
        }
        .textRole(.caption, weight: .semibold)
        .padding(.horizontal, Spacing.standard - Spacing.tight)
        .padding(.vertical, Spacing.tight)
        .background(Fill.selected, in: Capsule())
        .accessibilityElement(children: .combine)
    }
}
