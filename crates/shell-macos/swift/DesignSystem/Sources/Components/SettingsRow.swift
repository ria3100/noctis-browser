// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import SwiftUI

/// A form row: the setting's name (and a short description when it adds something) on the leading
/// side, its control at the trailing edge. A longer explanation goes behind a `HelpButton` after
/// the name. VoiceOver reads the name as the control's label.
/// Rows have no hover fill; they are not clickable themselves.
/// Where the name would get too little room beside the control, the control goes below it.
/// With `revealsControl` (a row of a list, such as a site with its Reset), the control shows only
/// while the pointer is over the row or focus is in it. A transparent control drops out of the
/// accessibility tree, so with VoiceOver or Full Keyboard Access on it always shows.
public struct SettingsRow<Control: View>: View {
    let title: String
    let description: String?
    let help: Help?
    let revealsControl: Bool
    let control: Control
    @State private var hovering = false
    @FocusState private var focused: Bool
    @Environment(\.accessibilityVoiceOverEnabled) private var voiceOver
    @Environment(\.showsAllControls) private var showsAllControls

    public init(_ title: String, description: String? = nil, help: Help? = nil, revealsControl: Bool = false, @ViewBuilder control: () -> Control) {
        self.title = title
        self.description = description
        self.help = help
        self.revealsControl = revealsControl
        self.control = control()
    }

    public var body: some View {
        LabeledContent {
            control
                .focused($focused)
                .opacity(controlShown ? 1 : 0)
                .animation(.hover, value: controlShown)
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
        .onHover { hovering = $0 }
    }

    private var controlShown: Bool {
        !revealsControl || hovering || focused || voiceOver || showsAllControls
            || NSApplication.shared.isFullKeyboardAccessEnabled
    }
}

private struct SettingsRowStyle: LabeledContentStyle {
    func makeBody(configuration: Configuration) -> some View {
        LabelAndControl(gap: Spacing.large, lineGap: Spacing.small) {
            configuration.label
            configuration.content
                .labelsHidden()
        }
        .padding(.vertical, Spacing.medium)
        .padding(.horizontal, Spacing.formInset)
    }
}

/// Two views: a label at the leading edge and a control at the trailing edge, or the control below
/// the label where the label would be narrower than `minimumLabel`.
private struct LabelAndControl: Layout {
    let minimumLabel: CGFloat = 120
    let gap: CGFloat
    let lineGap: CGFloat

    private struct Sizes {
        var label: CGSize
        var control: CGSize
        var stacked: Bool
    }

    private func sizes(width: CGFloat?, _ subviews: Subviews) -> Sizes {
        let control = subviews[1].sizeThatFits(.unspecified)
        guard let width, width.isFinite else {
            return Sizes(label: subviews[0].sizeThatFits(.unspecified), control: control, stacked: false)
        }
        let beside = width - control.width - gap
        // A label that is short enough stays beside the control at any width.
        let needed = min(minimumLabel, subviews[0].sizeThatFits(.unspecified).width)
        let stacked = beside < needed
        let label = subviews[0].sizeThatFits(ProposedViewSize(width: stacked ? width : beside, height: nil))
        guard stacked else { return Sizes(label: label, control: control, stacked: false) }
        let fitted = subviews[1].sizeThatFits(ProposedViewSize(width: min(width, control.width), height: nil))
        return Sizes(label: label, control: fitted, stacked: true)
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let sizes = sizes(width: proposal.width, subviews)
        let height =
            sizes.stacked
            ? sizes.label.height + lineGap + sizes.control.height : max(sizes.label.height, sizes.control.height)
        guard let width = proposal.width, width.isFinite else {
            return CGSize(width: sizes.label.width + gap + sizes.control.width, height: height)
        }
        return CGSize(width: width, height: height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let sizes = sizes(width: bounds.width, subviews)
        let label = ProposedViewSize(sizes.label)
        let control = ProposedViewSize(sizes.control)
        if sizes.stacked {
            subviews[0].place(at: bounds.origin, anchor: .topLeading, proposal: label)
            subviews[1].place(at: CGPoint(x: bounds.minX, y: bounds.maxY), anchor: .bottomLeading, proposal: control)
        } else {
            subviews[0].place(at: CGPoint(x: bounds.minX, y: bounds.midY), anchor: .leading, proposal: label)
            subviews[1].place(at: CGPoint(x: bounds.maxX, y: bounds.midY), anchor: .trailing, proposal: control)
        }
    }
}

/// A form row that opens something: a title with an optional detail at the trailing edge. Its
/// text starts where the text of `SettingsRow`s does.
public struct FormLinkRow: View {
    let title: String
    let detail: String?
    let label: String
    let action: () -> Void

    public init(_ title: String, action: @escaping () -> Void) {
        self.title = title
        self.detail = nil
        self.label = title
        self.action = action
    }

    /// `label` is what VoiceOver reads: the title and the detail, put together by the caller in
    /// the user's language.
    public init(_ title: String, detail: String, label: String, action: @escaping () -> Void) {
        self.title = title
        self.detail = detail
        self.label = label
        self.action = action
    }

    public var body: some View {
        Button(action: action) {
            HStack(spacing: Spacing.large) {
                Text(title)
                    .textRole(.body)
                    .foregroundStyle(ColorRole.text)
                    .frame(maxWidth: .infinity, alignment: .leading)
                if let detail {
                    Text(detail)
                        .textRole(.caption)
                        .foregroundStyle(ColorRole.secondaryText)
                        .lineLimit(1)
                }
                Image(systemName: "chevron.forward")
                    .font(TextRole.caption.font())
                    .foregroundStyle(ColorRole.tertiaryText)
            }
            .padding(.vertical, Spacing.medium)
            .padding(.horizontal, Spacing.formInset)
            .contentShape(.rect)
        }
        .buttonStyle(.row(selected: false))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(label)
        .accessibilityAddTraits(.isButton)
        .accessibilityAction(.default, action)
    }
}

extension Toggle {
    /// A switch whose track is filled with `Fill.on` when on, so on and off differ by more than the
    /// knob's position, in the key window or not, without the accent color. The row it sits in
    /// gives its name; VoiceOver gets a standard switch.
    public func formSwitch() -> some View {
        toggleStyle(FormSwitchStyle())
    }
}

struct FormSwitchStyle: ToggleStyle {
    func makeBody(configuration: Configuration) -> some View {
        FormSwitch(configuration: configuration)
    }
}

private struct FormSwitch: View {
    let configuration: ToggleStyleConfiguration
    @Environment(\.isEnabled) private var isEnabled

    var body: some View {
        let isOn = configuration.isOn
        Button {
            configuration.isOn.toggle()
        } label: {
            Capsule()
                .fill(isOn ? AnyShapeStyle(Fill.on) : AnyShapeStyle(Fill.selected))
                .overlay { Capsule().strokeBorder(Fill.border) }
                .overlay(alignment: isOn ? .trailing : .leading) {
                    Circle()
                        .fill(ColorRole.knob)
                        .overlay { Circle().strokeBorder(Fill.border) }
                        .shadow(color: .black.opacity(0.2), radius: 1, y: 0.5)
                        .padding(Sizing.switchKnobInset)
                }
                .frame(width: Sizing.switchWidth, height: Sizing.switchHeight)
                .contentShape(.capsule)
                .animation(.slide, value: isOn)
        }
        .buttonStyle(.plain)
        .opacity(isEnabled ? 1 : Sizing.disabledOpacity)
        .accessibilityRepresentation {
            Toggle(isOn: configuration.$isOn) { configuration.label }
        }
    }
}
