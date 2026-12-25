// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// What an empty list or page shows: a symbol, a title saying what is missing, a line on how to
/// fill it, and the actions that do.
public struct EmptyState<Actions: View>: View {
    let symbol: String
    let title: String
    let message: String?
    let actions: Actions

    /// The symbol's size: large enough to read as a picture, set apart from the text sizes.
    private static var symbolSize: CGFloat { 32 }

    public init(_ title: String, symbol: String, message: String? = nil, @ViewBuilder actions: () -> Actions) {
        self.title = title
        self.symbol = symbol
        self.message = message
        self.actions = actions()
    }

    public var body: some View {
        VStack(spacing: Spacing.medium) {
            Image(systemName: symbol)
                .font(.system(size: Self.symbolSize, weight: .light))
                .foregroundStyle(ColorRole.secondaryText)
                .accessibilityHidden(true)
            VStack(spacing: Spacing.small) {
                Text(title)
                    .textRole(.heading, weight: .semibold)
                    .foregroundStyle(ColorRole.text)
                if let message {
                    Text(message)
                        .textRole(.body)
                        .foregroundStyle(ColorRole.secondaryText)
                }
            }
            .multilineTextAlignment(.center)
            HStack(spacing: Spacing.standard) { actions }
                .padding(.top, Spacing.small)
        }
        .padding(Spacing.section)
        .frame(maxWidth: 360)
        .accessibilityElement(children: .contain)
    }
}

extension EmptyState where Actions == EmptyView {
    public init(_ title: String, symbol: String, message: String? = nil) {
        self.init(title, symbol: symbol, message: message) { EmptyView() }
    }
}
