// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// The gallery's pages.
public enum GalleryPage: String, CaseIterable, Identifiable, Sendable {
    case foundations, buttons, iconButtons, fields, forms, rows, emptyState, glass

    public var id: String { rawValue }

    var title: String {
        switch self {
        case .foundations: "Foundations"
        case .buttons: "Buttons"
        case .iconButtons: "Icon Buttons"
        case .fields: "Fields"
        case .forms: "Badges, Cards and Forms"
        case .rows: "List Rows"
        case .emptyState: "Empty State"
        case .glass: "Glass"
        }
    }

    var symbol: String {
        switch self {
        case .foundations: "square.grid.3x3"
        case .buttons: "button.horizontal"
        case .iconButtons: "star.square"
        case .fields: "character.cursor.ibeam"
        case .forms: "list.bullet.rectangle"
        case .rows: "list.bullet"
        case .emptyState: "tray"
        case .glass: "circle.lefthalf.filled"
        }
    }
}

/// One page of the gallery.
struct GalleryPageView: View {
    let page: GalleryPage
    let settings: GallerySettings
    let windowGlass: WindowGlassLook

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.section) {
            Text(page.title)
                .textRole(.title, weight: .bold)
                .foregroundStyle(ColorRole.text)
                .padding(.horizontal, Spacing.large)
            switch page {
            case .foundations: FoundationsPage(settings: settings)
            case .buttons: ButtonsPage(settings: settings)
            case .iconButtons: IconButtonsPage(settings: settings)
            case .fields: FieldsPage(settings: settings)
            case .forms: FormsPage(settings: settings)
            case .rows: RowsPage(settings: settings)
            case .emptyState: EmptyStatePage(settings: settings)
            case .glass: GlassPage(settings: settings, windowGlass: windowGlass)
            }
        }
        .padding(.vertical, Spacing.section)
        .frame(maxWidth: .infinity, alignment: .topLeading)
    }
}

// MARK: Foundations

private struct FoundationsPage: View {
    let settings: GallerySettings

    private static let colors: [(String, Color)] = [
        ("text", ColorRole.text), ("secondaryText", ColorRole.secondaryText),
        ("tertiaryText", ColorRole.tertiaryText), ("window", ColorRole.window),
        ("page", ColorRole.page), ("knob", ColorRole.knob), ("accent", ColorRole.accent), ("focusRing", ColorRole.focusRing),
        ("danger", ColorRole.danger), ("warning", ColorRole.warning), ("success", ColorRole.success),
    ]

    var body: some View {
        LightAndDark(settings) {
            GallerySection("Color roles") {
                LazyVGrid(columns: Array(repeating: GridItem(.flexible(), alignment: .leading), count: 2), alignment: .leading, spacing: Spacing.standard) {
                    ForEach(Self.colors, id: \.0) { name, color in
                        HStack(spacing: Spacing.standard) {
                            RoundedRectangle.rounded(Radius.button)
                                .fill(color)
                                .frame(width: 28, height: 20)
                                .overlay { RoundedRectangle.rounded(Radius.button).stroke(Fill.border) }
                            Text(name).textRole(.caption).foregroundStyle(ColorRole.text)
                        }
                    }
                }
            }
            GallerySection("Fills", note: "The text color at an alpha; stronger with Increase Contrast.") {
                SampleRow(spacing: Spacing.standard) {
                    ForEach(Fill.allCases, id: \.self) { fill in
                        VStack(spacing: Spacing.small) {
                            RoundedRectangle.rounded(Radius.row).fill(fill).frame(width: 64, height: 32)
                            Text(fill.name).textRole(.caption).foregroundStyle(ColorRole.secondaryText)
                        }
                    }
                }
            }
            GallerySection("Text") {
                VStack(alignment: .leading, spacing: Spacing.small) {
                    ForEach(TextRole.allCases, id: \.self) { role in
                        HStack(alignment: .firstTextBaseline, spacing: Spacing.standard) {
                            Text("\(role.name) \(Int(role.size))")
                                .textRole(.caption)
                                .foregroundStyle(ColorRole.secondaryText)
                                .frame(width: 80, alignment: .leading)
                            Text("Floating parts 浮いた部品")
                                .textRole(role)
                                .foregroundStyle(ColorRole.text)
                        }
                    }
                    HStack(spacing: Spacing.medium) {
                        Text("Text").foregroundStyle(ColorRole.text)
                        Text("Secondary").foregroundStyle(ColorRole.secondaryText)
                        Text("Tertiary").foregroundStyle(ColorRole.tertiaryText)
                    }
                    .textRole(.body)
                }
            }
            GallerySection("Spacing") {
                SampleRow(alignment: .bottom, spacing: Spacing.medium) {
                    ForEach(Spacing.all, id: \.0) { name, value in
                        VStack(spacing: Spacing.small) {
                            Rectangle().fill(ColorRole.secondaryText).frame(width: value, height: 16)
                            Text("\(name) \(Int(value))").textRole(.caption).foregroundStyle(ColorRole.secondaryText)
                        }
                    }
                }
            }
            GallerySection("Radius", note: "Inner corners follow the outer shape with ConcentricRectangle.") {
                SampleRow(spacing: Spacing.medium) {
                    ForEach(Radius.all, id: \.0) { name, value in
                        VStack(spacing: Spacing.small) {
                            RoundedRectangle.rounded(value).fill(Fill.selected).frame(width: 56, height: 40)
                            Text("\(name) \(Int(value))").textRole(.caption).foregroundStyle(ColorRole.secondaryText)
                        }
                    }
                }
            }
            GallerySection("Sizing") {
                SampleRow(alignment: .bottom, spacing: Spacing.standard) {
                    ForEach(Sizing.all, id: \.0) { name, value in
                        VStack(spacing: Spacing.small) {
                            RoundedRectangle.rounded(Radius.button).fill(Fill.selected).frame(width: 20, height: value)
                            Text("\(name)\n\(Int(value))").textRole(.caption).foregroundStyle(ColorRole.secondaryText)
                                .multilineTextAlignment(.center)
                                .fixedSize()
                        }
                    }
                }
            }
            GallerySection("Widths", note: "The few widths screens are laid out with, at a quarter of their size.") {
                VStack(alignment: .leading, spacing: Spacing.small) {
                    ForEach(Sizing.widths, id: \.0) { name, value in
                        HStack(spacing: Spacing.standard) {
                            RoundedRectangle.rounded(Radius.button).fill(Fill.selected).frame(width: value / 4, height: Spacing.standard)
                            Text("\(name) \(Int(value))").textRole(.caption).foregroundStyle(ColorRole.secondaryText)
                        }
                    }
                }
            }
            GallerySection("Motion", note: "Press Play; with Reduce Motion the moving roles fade or change at once.") {
                MotionDemo()
            }
        }
    }
}

private struct MotionDemo: View {
    @State private var moved = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.small) {
            Button(moved ? "Back" : "Play") { moved.toggle() }
                .buttonStyle(.normal)
            ForEach(Motion.allCases, id: \.self) { motion in
                HStack(spacing: Spacing.standard) {
                    Text(motion.name)
                        .textRole(.caption)
                        .foregroundStyle(ColorRole.secondaryText)
                        .frame(width: 48, alignment: .leading)
                    ZStack(alignment: moved && motion.moves(reduceMotion: reduceMotion) ? .trailing : .leading) {
                        Capsule().fill(Fill.hover).frame(height: 12)
                        Circle()
                            .fill(ColorRole.text.opacity(motion.moves(reduceMotion: reduceMotion) || !moved ? 1 : 0.4))
                            .frame(width: 12, height: 12)
                    }
                    .frame(width: 160)
                    .animation(motion, value: moved)
                }
            }
        }
    }
}

// MARK: Buttons

private struct ButtonsPage: View {
    let settings: GallerySettings

    var body: some View {
        LightAndDark(settings) {
            GallerySection("Text buttons", note: "Button(\"…\").buttonStyle(.primary / .normal / .destructive); .controlSize(.large) for 32 tall.") {
                StateGrid(rows: [
                    ("Primary", { AnyView(Button("Save") {}.buttonStyle(.primary)) }),
                    ("Normal", { AnyView(Button("Cancel") {}.buttonStyle(.normal)) }),
                    ("Destructive", { AnyView(Button("Delete") {}.buttonStyle(.destructive)) }),
                    ("Primary large", { AnyView(Button("Save") {}.buttonStyle(.primary).controlSize(.large)) }),
                    ("Normal large", { AnyView(Button("Cancel") {}.buttonStyle(.normal).controlSize(.large)) }),
                    ("Destructive large", { AnyView(Button("Delete") {}.buttonStyle(.destructive).controlSize(.large)) }),
                ])
            }
            GallerySection("Long titles") {
                VStack(alignment: .leading, spacing: Spacing.standard) {
                    Button("Save Changes to Every Document in This Window") {}.buttonStyle(.primary)
                    Button("Einstellungen für alle Fenster übernehmen und schließen") {}.buttonStyle(.normal)
                    Button("この端末に保存されたすべての閲覧履歴を削除") {}.buttonStyle(.destructive)
                }
            }
        }
    }
}

private struct IconButtonsPage: View {
    let settings: GallerySettings

    var body: some View {
        LightAndDark(settings) {
            GallerySection("Icon buttons", note: "A description for VoiceOver and a tooltip on every one; \"on\" is the selected fill and the filled symbol.") {
                StateGrid(rows: [
                    ("Standard 22", { IconButton("Share", symbol: "square.and.arrow.up") {} }),
                    ("Toolbar 28", { IconButton("Show Sidebar", symbol: "sidebar.left", size: .toolbar) {} }),
                    ("On", { IconButton("Bookmark", symbol: "star", isOn: true, size: .toolbar) {} }),
                ])
            }
        }
    }
}

// MARK: Fields

private struct FieldsPage: View {
    let settings: GallerySettings
    private static let states: [Interaction] = [.normal, .focused, .disabled]

    var body: some View {
        LightAndDark(settings) {
            GallerySection("Input fields", note: "Fields have no hover or pressed look, like the system's.") {
                StateGrid(states: Self.states, rows: [
                    ("Empty", { AnyView(InputField("Name", text: .constant(""), placeholder: "Space name").frame(width: 150)) }),
                    ("Filled", { AnyView(InputField("Name", text: .constant("Work"), placeholder: "Space name").frame(width: 150)) }),
                    ("Error", { AnyView(InputField("Name", text: .constant("Work"), error: "Use another name").frame(width: 150)) }),
                ])
            }
            GallerySection("Search fields") {
                StateGrid(states: Self.states, rows: [
                    ("Standard", { AnyView(SearchField("Search", text: .constant(""), clearLabel: "Clear", placeholder: "Search").frame(width: 150)) }),
                    ("With text", { AnyView(SearchField("Search", text: .constant("glass"), clearLabel: "Clear", placeholder: "Search").frame(width: 150)) }),
                ])
                SearchField("Search", text: .constant(""), clearLabel: "Clear", placeholder: "Search or enter address", size: .large)
                    .frame(width: 420)
            }
            GallerySection("Long text") {
                VStack(alignment: .leading, spacing: Spacing.standard) {
                    InputField("Address", text: .constant("https://example.com/a/very/long/path/that/does/not/fit/in/the/field?query=1"))
                        .frame(width: 280)
                    InputField("Name", text: .constant("Work"), error: "This name is already used by another space in this profile")
                        .frame(width: 280)
                    TextArea("Prompt", text: .constant("Summarize the open tabs.\nThen list what changed since yesterday."))
                        .frame(width: 280)
                }
            }
        }
    }
}

// MARK: Forms

private struct FormsPage: View {
    let settings: GallerySettings
    @State private var toggle = true
    @State private var choice = 1

    var body: some View {
        LightAndDark(settings) {
            GallerySection("Badges") {
                HStack(spacing: Spacing.standard) {
                    Badge("3")
                    Badge("Beta")
                    Badge("Synced", role: .success)
                    Badge("Needs review", role: .warning)
                    Badge("Failed", role: .danger)
                }
                Badge("A badge with a much longer label than usual")
            }
            GallerySection("Form section", note: "Standard controls (Picker, Divider) are used as they are; switches take formSwitch(). The page title, headings and row text start at Spacing.formInset.") {
                FormTitle("General")
                FormSection("Appearance", description: "How windows look.") {
                    SettingsRow("Theme") {
                        Picker("Theme", selection: $choice) {
                            Text("System").tag(0)
                            Text("Light").tag(1)
                            Text("Dark").tag(2)
                        }
                    }
                    SettingsRow(
                        "Show the sidebar",
                        description: "Tabs and spaces on the leading side.",
                        help: Help(label: "Help for Show the sidebar", text: "A longer explanation goes behind the question mark: its tooltip, and a popover when pressed. Esc closes only the popover.")
                    ) {
                        Toggle("Show the sidebar", isOn: $toggle).formSwitch()
                    }
                    SettingsRow("A setting with a long name that wraps onto a second line in narrow windows", description: "And a description that is longer than one short line should be.") {
                        Button("Choose…") {}.buttonStyle(.normal)
                    }
                    SettingsRow("A switch that is off") {
                        Toggle("A switch that is off", isOn: .constant(false)).formSwitch()
                    }
                }
                FormSection("Results") {
                    FormLinkRow("Put unused tabs to sleep", detail: "Behavior", label: "Put unused tabs to sleep, Behavior") {}
                    FormLinkRow("Open the agent", detail: "New Tab", label: "Open the agent, New Tab") {}
                }
                FormSection("Sites") {
                    VStack(spacing: 0) {
                        SettingsRow("https://example.com", description: "Last used 25 Dec 2026") {
                            Button("Remove") {}.buttonStyle(.normal)
                        }
                        ChoiceGrid(GalleryChoice.all, caption: \.name) { choice in
                            Picker(choice.name, selection: .constant(choice.id % 3)) {
                                Text("Ask").tag(0)
                                Text("Allow").tag(1)
                                Text("Don’t Allow").tag(2)
                            }
                        }
                    }
                }
                FormSection("An Installed Item  1.2", description: "Its own description, under a heading with its icon.", icon: Image(systemName: "puzzlepiece.extension")) {
                    SettingsRow("Source", description: "Added from a file") {
                        Button("Remove…") {}.buttonStyle(.destructive)
                    }
                    SettingsRow("Copy this line") {
                        Text("NAME=value").codeText().textSelection(.enabled)
                    }
                }
            }
            GallerySection("Card with free content") {
                Card(padded: true) {
                    VStack(alignment: .leading, spacing: Spacing.tight) {
                        SectionHeader("Inside a card").padding(.horizontal, -Spacing.formInset)
                        Text("Cards hold rows or free content on a page.")
                            .textRole(.caption)
                            .foregroundStyle(ColorRole.secondaryText)
                    }
                }
            }
        }
    }
}

// MARK: Rows

private struct RowsPage: View {
    let settings: GallerySettings

    var body: some View {
        LightAndDark(settings) {
            GallerySection("List rows", note: "Pressed and selected share the selected fill; a selected row under the pointer adds the hover fill, except in dark with Increase Contrast, where the selected fill has an edge.") {
                StateGrid(rows: [
                    ("Row", { AnyView(ListRow("Docs", symbol: "globe", detail: "2m", label: "Docs, 2m") {}.frame(width: 96)) }),
                    ("Selected", { AnyView(ListRow("Docs", symbol: "globe", detail: "2m", label: "Docs, 2m", isSelected: true) {}.frame(width: 96)) }),
                    ("Site icon", { AnyView(ListRow("Docs", image: Image(systemName: "swift"), detail: "2m", label: "Docs, 2m") {}.frame(width: 96)) }),
                ])
            }
            GallerySection("Tiles", note: "A shortcut in a grid: its icon, else the title's first letter; a symbol for an add tile.") {
                StateGrid(rows: [
                    ("Letter", { AnyView(Tile("Wikipedia") {}) }),
                    ("Symbol", { AnyView(Tile("Add Shortcut", symbol: "plus") {}) }),
                ])
            }
            GallerySection("Floating list", note: "Whole rows with an even inset; the row at an edge fades while more lie beyond it. Over a saturated page.") {
                FloatingList(GallerySampleRow.samples, highlighted: 1, maxRows: 4) { row, highlighted in
                    ListRow(row.title, symbol: "globe", detail: row.detail, label: "\(row.title), \(row.detail)", isSelected: highlighted) {}
                }
                .frame(width: 320)
                .padding(Spacing.large)
                .background { GlassBackdrop.vivid.view }
                .clipShape(.rounded(Radius.panel))
            }
            GallerySection("Long text", note: "Titles truncate at the end, details in the middle; the whole title is in the tooltip.") {
                VStack(spacing: 0) {
                    ListRow("A page with a very long title that does not fit in the row at all", symbol: "globe", detail: "https://example.com/a/long/path", label: "A long title, https://example.com/a/long/path") {}
                    ListRow("A recently closed page whose title is far too long to leave room for anything", symbol: "globe", detail: "12 minutes ago", label: "A long title, 12 minutes ago") {}
                    ListRow("Selected row", symbol: "clock", detail: "Yesterday", label: "Selected row, Yesterday", isSelected: true) {}
                    ListRow("日本語のタイトルが長いページの行の表示を確かめる", symbol: "star", detail: "3", label: "日本語のタイトル、3") {}
                }
                .padding(Spacing.standard)
                .containerShape(.rounded(Radius.panel))
                .surface(.card, in: .rounded(Radius.panel))
            }
        }
    }
}

private struct EmptyStatePage: View {
    let settings: GallerySettings

    var body: some View {
        LightAndDark(settings) {
            EmptyState("No Downloads", symbol: "arrow.down.circle", message: "Files you download appear here.") {
                Button("Open Downloads Folder") {}.buttonStyle(.normal)
            }
            .frame(maxWidth: .infinity)
            EmptyState("No results for a search with a long query", symbol: "magnifyingglass", message: "Check the spelling, or search the web for the same words instead of your history.")
                .frame(maxWidth: .infinity)
        }
    }
}

private struct GallerySampleRow: Identifiable {
    let title: String
    let detail: String
    var id: String { title }

    static let samples = (1...10).map { GallerySampleRow(title: "Suggestion \($0)", detail: "example.com") }
}

private struct GalleryChoice: Identifiable {
    let id: Int
    let name: String
    static let all = ["Notifications", "Camera", "Microphone", "Location", "Agent actions (Space)", "Pop-ups", "Insecure HTTP"]
        .enumerated().map { GalleryChoice(id: $0, name: $1) }
}
