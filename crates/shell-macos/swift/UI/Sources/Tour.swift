// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import SwiftUI

/// The tour: welcome, import, appearance, agents and terminal, done. The window is always dark;
/// Esc ends it from anywhere (the window's own view handles it). Every control changes the real
/// setting at once.
@MainActor @Observable
final class TourModel {
    var snapshot: TourSnapshot
    /// The browser to import from and the profile to import into (indices into the snapshot).
    var source = 0
    var profile = 0
    let rust: RustBridge

    init(snapshot: TourSnapshot, rust: RustBridge) {
        self.snapshot = snapshot
        self.rust = rust
    }

    func apply(_ snapshot: TourSnapshot) {
        self.snapshot = snapshot
        if source >= snapshot.sources.count { source = 0 }
        if profile >= snapshot.profiles.count { profile = 0 }
    }
}

private enum TourStep: Int {
    case welcome, importing, appearance, agents, done

    /// The pages between the welcome and done pages have the bar of steps; those two have their
    /// own button.
    var hasBar: Bool { self != .welcome && self != .done }
}

struct TourScreen: View {
    @Bindable var model: TourModel
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let step = TourStep(rawValue: Int(model.snapshot.step)) ?? .welcome
        VStack(spacing: 0) {
            StepIndicator(
                count: Int(model.snapshot.steps),
                current: Int(model.snapshot.step),
                label: L10n.tourStep(step: Int(model.snapshot.step) + 1, count: Int(model.snapshot.steps))
            )
            .padding(.top, Spacing.section + Spacing.small)
            .frame(height: TourLayout.top, alignment: .top)
            ZStack {
                page(step)
                    .id(step)
                    .transition(.opacity)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
            .animation(Motion.slide.animation(reduceMotion: reduceMotion), value: step)
            if step.hasBar {
                bar(step)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(ColorRole.window)
        .ignoresSafeArea()
    }

    @ViewBuilder private func page(_ step: TourStep) -> some View {
        switch step {
        case .welcome: WelcomePage(model: model)
        case .importing: ImportPage(model: model)
        case .appearance: AppearancePage(model: model)
        case .agents: AgentsPage(model: model)
        case .done: DonePage(model: model)
        }
    }

    private func bar(_ step: TourStep) -> some View {
        HStack(spacing: Spacing.medium) {
            if step.rawValue > 1 {
                BarButton(title: L10n.tourBack) { model.rust.send(.tourBack) }
                    .buttonStyle(.normal)
            }
            Spacer()
            BarButton(title: model.snapshot.first ? L10n.tourSkip : L10n.tourClose) { model.rust.send(.tourEnd) }
                .buttonStyle(.normal)
            BarButton(title: L10n.tourContinue) { model.rust.send(.tourContinue) }
                .buttonStyle(.primary)
                .keyboardShortcut(.defaultAction)
        }
        .padding(.horizontal, Spacing.section)
        .frame(height: TourLayout.bottom)
    }
}

/// A button of the bar of steps, at least `Sizing.barButton` wide so the three line up.
private struct BarButton: View {
    let title: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Text(title).frame(minWidth: Sizing.barButton - 2 * Sizing.buttonPadding)
        }
    }
}

private enum TourLayout {
    /// The title bar and the step dots above the pages, and the bar of steps below them.
    static let top: CGFloat = 52
    static let bottom: CGFloat = 64
}

/// A page's title and what it is for.
private struct TourHeader: View {
    let title: String
    let message: String

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.standard) {
            Text(title)
                .textRole(.title, weight: .bold)
                .foregroundStyle(ColorRole.text)
                .accessibilityAddTraits(.isHeader)
            Text(message)
                .textRole(.body)
                .foregroundStyle(ColorRole.secondaryText)
                .fixedSize(horizontal: false, vertical: true)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, Spacing.formInset)
    }
}

/// A page with a heading, then its content. The heading's text starts at `Spacing.formInset`
/// inside the content's edge, where section headings and the text of rows start. Content taller
/// than the page scrolls, with the system's soft edge at the bottom.
private struct HeadedPage<Content: View>: View {
    let title: String
    let message: String
    @ViewBuilder let content: Content

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Spacing.section) {
                TourHeader(title: title, message: message)
                content
            }
            .padding(.horizontal, Spacing.page)
            .padding(.top, Spacing.standard)
            .frame(maxWidth: .infinity, alignment: .topLeading)
        }
        .scrollBounceBehavior(.basedOnSize)
        .scrollEdgeEffectStyle(.soft, for: .bottom)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }
}

private struct AppIcon: View {
    var body: some View {
        Image(nsImage: NSApplication.shared.applicationIconImage)
            .resizable()
            .frame(width: Sizing.appIcon, height: Sizing.appIcon)
            .accessibilityHidden(true)
    }
}

/// The main button of a page that greets; Return presses it.
private struct LargeButton: View {
    let title: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Text(title).frame(minWidth: Sizing.largeButton - 2 * Sizing.buttonPadding)
        }
        .buttonStyle(.primary)
        .controlSize(.large)
        .keyboardShortcut(.defaultAction)
    }
}

private struct WelcomePage: View {
    let model: TourModel

    var body: some View {
        VStack(spacing: Spacing.large) {
            AppIcon()
            Text(L10n.tourWelcomeTitle)
                .textRole(.display, weight: .bold)
                .foregroundStyle(ColorRole.text)
                .accessibilityAddTraits(.isHeader)
            Text(L10n.tourWelcomeMessage)
                .textRole(.lead)
                .foregroundStyle(ColorRole.secondaryText)
                .multilineTextAlignment(.center)
                .frame(maxWidth: Sizing.searchWidth - Spacing.page)
                .fixedSize(horizontal: false, vertical: true)
            LargeButton(title: L10n.tourStart) { model.rust.send(.tourContinue) }
            Text(model.snapshot.first ? L10n.tourWelcomeHint : L10n.tourWelcomeHintLater)
                .textRole(.caption)
                .foregroundStyle(ColorRole.secondaryText)
        }
        .padding(.top, Spacing.section + Spacing.large)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
    }
}

private struct ImportPage: View {
    @Bindable var model: TourModel

    var body: some View {
        HeadedPage(title: L10n.tourImportTitle, message: L10n.tourImportMessage) {
            let snapshot = model.snapshot
            VStack(alignment: .leading, spacing: Spacing.medium) {
                if snapshot.sources.isEmpty {
                    Text(L10n.tourImportNone)
                        .textRole(.body)
                        .foregroundStyle(ColorRole.secondaryText)
                        .padding(.leading, Spacing.formInset)
                } else {
                    Card {
                        Picker(L10n.tourImportTitle, selection: $model.source) {
                            ForEach(snapshot.sources.indices, id: \.self) { index in
                                Text(snapshot.sources[index].name).tag(index)
                            }
                        }
                        .pickerStyle(.radioGroup)
                        .labelsHidden()
                        .padding(.vertical, Spacing.medium)
                        .padding(.horizontal, Spacing.formInset)
                    }
                    // Under the card, controls and text start where its text starts.
                    VStack(alignment: .leading, spacing: Spacing.medium) {
                        if !snapshot.profiles.isEmpty {
                            HStack(spacing: Spacing.standard) {
                                Text(L10n.tourImportProfile)
                                    .textRole(.body)
                                Picker(L10n.tourImportProfile, selection: $model.profile) {
                                    ForEach(snapshot.profiles.indices, id: \.self) { index in
                                        Text(snapshot.profiles[index]).tag(index)
                                    }
                                }
                                .labelsHidden()
                                .fixedSize()
                            }
                        }
                        HStack(spacing: Spacing.medium) {
                            Button(L10n.tourImportButton) {
                                model.rust.send(.tourImport(source: UInt32(model.source), profile: UInt32(model.profile)))
                            }
                            .buttonStyle(.normal)
                            .disabled(snapshot.importStatus == .importing)
                            if snapshot.importStatus == .importing {
                                ProgressView().controlSize(.small)
                            }
                        }
                        status(snapshot.importStatus)
                    }
                    .padding(.leading, Spacing.formInset)
                }
            }
            .frame(width: TourLayout.narrow, alignment: .leading)
        }
    }

    @ViewBuilder private func status(_ status: TourImportStatus?) -> some View {
        switch status {
        case nil:
            EmptyView()
        case .importing:
            statusText(L10n.tourImportImporting)
        case let .done(browser, summary):
            statusText(L10n.tourImportDone(browser: browser, summary: summary))
        case let .failed(message, needsPermission):
            statusText(message)
            if needsPermission {
                Button(L10n.tourImportOpenSettings) { model.rust.send(.tourOpenFullDiskAccess) }
                    .buttonStyle(.normal)
            }
        }
    }

    private func statusText(_ text: String) -> some View {
        Text(text)
            .textRole(.caption)
            .foregroundStyle(ColorRole.secondaryText)
            .fixedSize(horizontal: false, vertical: true)
    }
}

extension TourLayout {
    /// The single column of the import page.
    static let narrow: CGFloat = 520
}

private struct AppearancePage: View {
    let model: TourModel

    var body: some View {
        let snapshot = model.snapshot
        let themes: [(ThemeChoice, String)] = [
            (.system, L10n.windowThemeSystem), (.light, L10n.windowThemeLight), (.dark, L10n.windowThemeDark),
        ]
        HeadedPage(title: L10n.tourAppearanceTitle, message: L10n.tourAppearanceMessage) {
            HStack(alignment: .top, spacing: Spacing.column) {
                BrowserPreview(snapshot: snapshot)
                FormSection(nil) {
                    SettingsRow(L10n.tourTheme) {
                        Picker(L10n.tourTheme, selection: Binding { snapshot.theme } set: { model.rust.send(.setTheme(theme: $0)) }) {
                            ForEach(themes, id: \.0) { Text($0.1).tag($0.0) }
                        }
                    }
                    SettingsRow(L10n.tourSearchEngine) {
                        Picker(L10n.tourSearchEngine, selection: Binding { snapshot.engine } set: { model.rust.send(.setSearchEngine(key: $0)) }) {
                            ForEach(snapshot.engines, id: \.key) { Text($0.name).tag($0.key) }
                        }
                    }
                    SettingsRow(L10n.tourBlocking) {
                        Toggle(L10n.tourBlocking, isOn: Binding { snapshot.contentBlocking } set: { model.rust.send(.setContentBlocking(on: $0)) })
                            .formSwitch()
                    }
                    SettingsRow(L10n.tourCookieConsent) {
                        Toggle(L10n.tourCookieConsent, isOn: Binding { snapshot.cookieConsent } set: { model.rust.send(.setCookieConsent(on: $0)) })
                            .formSwitch()
                    }
                }
            }
        }
    }
}

/// A small browser window that follows the choices on the appearance page: its theme (System
/// follows the system, as the tour window is always dark), the search engine in the address
/// field, an ad unless blocking is on and a cookie banner unless rejecting them is on.
private struct BrowserPreview: View {
    let snapshot: TourSnapshot
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var scheme: ColorScheme {
        switch snapshot.theme {
        case .light: .light
        case .dark: .dark
        case .system: NSApplication.shared.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? .dark : .light
        }
    }

    var body: some View {
        PreviewDrawing(snapshot: snapshot)
            .environment(\.colorScheme, scheme)
            .frame(width: Sizing.previewWidth, height: Sizing.previewHeight)
            .animation(Motion.fade.animation(reduceMotion: reduceMotion), value: snapshot.contentBlocking)
            .animation(Motion.fade.animation(reduceMotion: reduceMotion), value: snapshot.cookieConsent)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(L10n.tourPreview)
            .accessibilityAddTraits(.isImage)
    }
}

private struct PreviewDrawing: View {
    let snapshot: TourSnapshot

    /// The drawing's own proportions: a window at a small scale.
    private enum Shape {
        static let inset: CGFloat = 6
        static let sidebar: CGFloat = 84
        static let light: CGFloat = 8
        static let spaceDot: CGFloat = 10
        static let tabHeight: CGFloat = 14
        static let tabCount = 5
        static let address: CGFloat = 20
        static let line: CGFloat = 6
        static let lineWidths: [CGFloat] = [0.55, 0.9, 0.82, 0.88, 0.6, 0.75]
        static let ad = CGSize(width: 96, height: 44)
        static let cookie: CGFloat = 22
        static let smallText: CGFloat = 9
        static let adOpacity = 0.35
        static let radius: CGFloat = 7
        static let smallRadius: CGFloat = 4
    }

    var body: some View {
        HStack(alignment: .top, spacing: Shape.inset) {
            VStack(alignment: .leading, spacing: Spacing.standard) {
                HStack(spacing: Spacing.small) {
                    ForEach(0 ..< 3, id: \.self) { _ in
                        Circle().fill(ColorRole.tertiaryText).frame(width: Shape.light, height: Shape.light)
                    }
                }
                .padding(.top, Spacing.standard)
                Circle().fill(ColorRole.text).frame(width: Shape.spaceDot, height: Shape.spaceDot)
                ForEach(0 ..< Shape.tabCount, id: \.self) { index in
                    RoundedRectangle(cornerRadius: Shape.tabHeight / 3)
                        .fill(index == 0 ? Fill.on : Fill.selected)
                        .frame(height: Shape.tabHeight)
                }
            }
            .padding(Shape.inset)
            .frame(width: Shape.sidebar, alignment: .top)
            .frame(maxHeight: .infinity, alignment: .top)
            .background(Fill.selected, in: .rect(cornerRadius: Shape.radius))
            VStack(spacing: Spacing.small) {
                Text(L10n.tourPreviewSearch(engine: snapshot.engines.first { $0.key == snapshot.engine }?.name ?? ""))
                    .font(.system(size: Shape.smallText))
                    .foregroundStyle(ColorRole.secondaryText)
                    .lineLimit(1)
                    .padding(.horizontal, Spacing.standard)
                    .frame(maxWidth: .infinity, minHeight: Shape.address, alignment: .leading)
                    .background(Fill.hover, in: .rect(cornerRadius: Shape.address / 3))
                ZStack(alignment: .bottom) {
                    VStack(alignment: .leading, spacing: Shape.line) {
                        ForEach(Shape.lineWidths.indices, id: \.self) { index in
                            GeometryReader { proxy in
                                Capsule().fill(Fill.selected)
                                    .frame(width: proxy.size.width * Shape.lineWidths[index], height: Shape.line)
                            }
                            .frame(height: Shape.line)
                        }
                        if !snapshot.contentBlocking {
                            Text(L10n.tourPreviewAd)
                                .font(.system(size: Shape.smallText))
                                .foregroundStyle(ColorRole.secondaryText)
                                .padding(Spacing.small)
                                .frame(width: Shape.ad.width, height: Shape.ad.height, alignment: .topLeading)
                                .background(ColorRole.warning.opacity(Shape.adOpacity), in: .rect(cornerRadius: Shape.smallRadius))
                                .transition(.opacity)
                        }
                    }
                    .padding(Spacing.medium)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    if !snapshot.cookieConsent {
                        Text(L10n.tourPreviewCookie)
                            .font(.system(size: Shape.smallText))
                            .foregroundStyle(ColorRole.secondaryText)
                            .lineLimit(1)
                            .padding(.horizontal, Spacing.standard)
                            .frame(maxWidth: .infinity, minHeight: Shape.cookie, alignment: .leading)
                            .background(Fill.selected, in: .rect(cornerRadius: Shape.smallRadius))
                            .padding(Spacing.small)
                            .transition(.opacity)
                    }
                }
                .background(ColorRole.page, in: .rect(cornerRadius: Shape.radius))
            }
            .padding(.vertical, Shape.inset)
            .padding(.trailing, Shape.inset)
        }
        .background(ColorRole.window, in: .rect(cornerRadius: Radius.panel))
        .overlay(RoundedRectangle(cornerRadius: Radius.panel).strokeBorder(Fill.border))
    }
}

private struct AgentsPage: View {
    let model: TourModel

    var body: some View {
        let snapshot = model.snapshot
        HeadedPage(title: L10n.tourAgentsTitle, message: L10n.tourAgentsMessage) {
            HStack(alignment: .top, spacing: Spacing.column) {
                VStack(alignment: .leading, spacing: Spacing.large) {
                    FormSection(L10n.tourAgentsBuiltin) {
                        ForEach(snapshot.chatAgents, id: \.title) { agent in
                            SettingsRow(agent.title) {
                                switch agent.found {
                                case nil:
                                    Text(L10n.tourAgentChecking).foregroundStyle(ColorRole.secondaryText)
                                case true?:
                                    Text(L10n.tourAgentFound).foregroundStyle(ColorRole.success)
                                case false?:
                                    Text(L10n.tourAgentMissing).foregroundStyle(ColorRole.secondaryText)
                                }
                            }
                        }
                    }
                    FormSection(L10n.tourDevelopment) {
                        SettingsRow(L10n.settingsUseTerminal, description: L10n.settingsUseTerminalDescription) {
                            Toggle(L10n.settingsUseTerminal, isOn: Binding { snapshot.terminalEnabled } set: { model.rust.send(.setTerminalEnabled(on: $0)) })
                                .formSwitch()
                        }
                    }
                }
                // Each column reads through before the next.
                .accessibilityElement(children: .contain)
                FormSection(L10n.tourAgentsExternal) {
                    ForEach(snapshot.clients, id: \.key) { client in
                        SettingsRow(
                            client.title,
                            description: snapshot.testBuild
                                ? L10n.agentClientsTestBuild
                                : client.registered
                                ? L10n.tourAgentRegisteredDescription(file: client.location)
                                : L10n.tourAgentRegisterDescription(file: client.location)
                        ) {
                            Button(client.registered && !snapshot.testBuild ? L10n.tourAgentRegistered : L10n.tourAgentRegister) {
                                model.rust.send(.tourRegisterClient(client: client.key))
                            }
                            .buttonStyle(.normal)
                            .disabled(client.registered || snapshot.testBuild)
                        }
                    }
                }
                .accessibilityElement(children: .contain)
            }
        }
    }
}

private struct DonePage: View {
    let model: TourModel

    var body: some View {
        VStack(spacing: Spacing.large) {
            AppIcon()
            Text(L10n.tourDoneTitle)
                .textRole(.display, weight: .bold)
                .foregroundStyle(ColorRole.text)
                .accessibilityAddTraits(.isHeader)
            Text(L10n.tourDoneMessage)
                .textRole(.lead)
                .foregroundStyle(ColorRole.secondaryText)
            VStack(alignment: .leading, spacing: Spacing.large) {
                tip("command", L10n.tourDoneTipTab)
                tip("square.stack", L10n.tourDoneTipSpace)
                tip("gearshape", L10n.tourDoneTipSettings)
            }
            .frame(maxWidth: Sizing.searchWidth - Spacing.page)
            LargeButton(title: model.snapshot.first ? L10n.tourDoneStart : L10n.tourClose) { model.rust.send(.tourEnd) }
        }
        .padding(.top, Spacing.section + Spacing.large)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
    }

    private func tip(_ symbol: String, _ text: String) -> some View {
        HStack(alignment: .top, spacing: Spacing.medium) {
            Image(systemName: symbol)
                .frame(width: Sizing.icon)
                .foregroundStyle(ColorRole.secondaryText)
                .accessibilityHidden(true)
            Text(text)
                .textRole(.body)
                .foregroundStyle(ColorRole.text)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// Makes the tour screen for view `view` from a JSON `TourSnapshot`; returns a +1 retained
/// NSView, or null if the snapshot cannot be read.
@_cdecl("noctis_ui_tour_view")
public func noctisUITourView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let snapshot = decode(TourSnapshot.self, json, len) else { return nil }
    let model = TourModel(snapshot: snapshot, rust: RustBridge(view: view))
    let host = SwiftScreenHost(viewID: view, model: model, rebuildsOnAppearance: false, measures: false, apply: { model, json, len in
        if let snapshot = decode(TourSnapshot.self, json, len) { model.apply(snapshot) }
    }, content: { TourScreen(model: $0).accessibilityPreview(debugAccessibility) })
    return Unmanaged.passRetained(host as NSView).toOpaque()
}
