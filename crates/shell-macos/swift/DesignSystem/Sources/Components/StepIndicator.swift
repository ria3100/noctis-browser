// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Where a sequence of pages is: a dot per step, the current one in the text color. VoiceOver
/// reads `label` (such as "Step 2 of 5") as one element.
public struct StepIndicator: View {
    let count: Int
    let current: Int
    let label: String

    public init(count: Int, current: Int, label: String) {
        self.count = count
        self.current = current
        self.label = label
    }

    public var body: some View {
        HStack(spacing: Spacing.standard) {
            ForEach(0 ..< count, id: \.self) { index in
                Circle()
                    .fill(index == current ? ColorRole.text : ColorRole.tertiaryText)
                    .frame(width: Sizing.stepDot, height: Sizing.stepDot)
            }
        }
        .animation(.fade, value: current)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(label)
        .accessibilityAddTraits(.isStaticText)
    }
}
