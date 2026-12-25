// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import Observation
import SwiftUI

/// The General settings pane's sections. The pane title, the pane list and search stay in AppKit.
@Observable
final class GeneralModel {
    var snapshot: GeneralSnapshot
    let rust: RustBridge

    init(snapshot: GeneralSnapshot, rust: RustBridge) {
        self.snapshot = snapshot
        self.rust = rust
    }
}

struct GeneralSettings: View {
    @Bindable var model: GeneralModel

    var body: some View {
        let snapshot = model.snapshot
        VStack(alignment: .leading, spacing: Spacing.section) {
            FormSection(L10n.settingsHeadingSystem) {
                SettingsRow(
                    L10n.settingsDefaultBrowser,
                    description: snapshot.isDefaultBrowser ? L10n.settingsDefaultBrowserIsDefault : L10n.settingsDefaultBrowserDescription
                ) {
                    Button(L10n.settingsDefaultBrowserMake) { model.rust.send(.makeDefaultBrowser) }
                        .buttonStyle(.normal)
                        .disabled(snapshot.isDefaultBrowser)
                }
                SettingsRow(L10n.settingsLanguage, description: L10n.settingsLanguageNote) {
                    Picker(L10n.settingsLanguage, selection: languageBinding) {
                        Text(L10n.settingsLanguageSystem).tag("")
                        ForEach(snapshot.languages, id: \.code) { language in
                            Text(language.name).tag(language.code)
                        }
                    }
                    .disabled(!snapshot.languageEditable)
                }
                if snapshot.restartNeeded {
                    SettingsRow(L10n.settingsLanguageRestartTitle) {
                        Button(L10n.settingsLanguageRestart) { model.rust.send(.restart) }
                            .buttonStyle(.normal)
                    }
                }
            }
            FormSection(L10n.settingsHeadingShortcutsHelp) {
                SettingsRow(L10n.settingsCloseWindowShortcut, description: L10n.settingsCloseWindowShortcutDescription) {
                    Toggle(L10n.settingsCloseWindowShortcut, isOn: closeShortcutBinding)
                        .toggleStyle(.switch)
                }
                SettingsRow(L10n.settingsTour) {
                    Button(L10n.settingsTourShow) { model.rust.send(.showTour) }
                        .buttonStyle(.normal)
                }
            }
        }
    }

    // Controls show the change at once; Rust's next snapshot confirms or corrects it.

    private var languageBinding: Binding<String> {
        Binding {
            model.snapshot.chosenLanguage ?? ""
        } set: { code in
            model.snapshot.chosenLanguage = code.isEmpty ? nil : code
            model.rust.send(.setLanguage(code: code.isEmpty ? nil : code))
        }
    }

    private var closeShortcutBinding: Binding<Bool> {
        Binding {
            model.snapshot.closeWindowShortcut
        } set: { on in
            model.snapshot.closeWindowShortcut = on
            model.rust.send(.setCloseWindowShortcut(on: on))
        }
    }
}

/// Makes the General pane for view `view` from a JSON `GeneralSnapshot`; returns a +1 retained
/// NSView, or null if the snapshot cannot be read.
@_cdecl("noctis_ui_general_view")
public func noctisUIGeneralView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let snapshot = decode(GeneralSnapshot.self, json, len) else { return nil }
    let model = GeneralModel(snapshot: snapshot, rust: RustBridge(view: view))
    let host = SwiftScreenHost(viewID: view, model: model, rebuildsOnAppearance: false, apply: { model, json, len in
        if let snapshot = decode(GeneralSnapshot.self, json, len) { model.snapshot = snapshot }
    }, content: { GeneralSettings(model: $0) })
    return Unmanaged.passRetained(host as NSView).toOpaque()
}
