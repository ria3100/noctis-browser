// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import SwiftUI

extension LibraryRow: Identifiable {
    /// A page's URL; a site heading's site after a character no URL has.
    public var id: String { pages == nil ? url : "\u{0}" + title }
}

extension RustBridge {
    func library(_ action: LibraryAction) {
        send(.library(action: action))
    }
}

/// The History or Bookmarks window: Rust's rows, and the search, selection and column layout the
/// screen keeps.
@MainActor @Observable
final class LibraryModel {
    var snapshot: LibrarySnapshot
    var query = ""
    var selection = Set<String>()
    /// The rows whose appearing loads the next page.
    private(set) var nearEnd = Set<String>()
    /// The row count a next page was last asked for, so each page is asked for once.
    private var requested: Int?
    private(set) var formatter = DateFormatter()
    let rust: RustBridge
    weak var searchField: NSTextField?

    init(snapshot: LibrarySnapshot, rust: RustBridge) {
        self.snapshot = snapshot
        self.rust = rust
        prepare(previous: nil)
    }

    func apply(_ snapshot: LibrarySnapshot) {
        let previous = self.snapshot
        self.snapshot = snapshot
        prepare(previous: previous)
    }

    private func prepare(previous: LibrarySnapshot?) {
        if previous?.locale != snapshot.locale {
            let formatter = DateFormatter()
            formatter.dateStyle = .medium
            formatter.timeStyle = .short
            formatter.doesRelativeDateFormatting = true
            formatter.locale = Locale(identifier: snapshot.locale)
            self.formatter = formatter
        }
        nearEnd = snapshot.complete ? [] : Set(snapshot.rows.suffix(Self.loadAhead).map(\.url))
        if previous?.rows.count != snapshot.rows.count || previous?.generation != snapshot.generation {
            requested = nil
        }
        let shown = Set(snapshot.rows.map(\.id))
        if !selection.isSubset(of: shown) {
            selection.formIntersection(shown)
        }
        if previous?.shown != snapshot.shown, let field = searchField {
            field.window?.makeFirstResponder(field)
        }
    }

    /// How many rows before the end the next page starts loading.
    private static let loadAhead = 40

    func rowAppeared(_ row: LibraryRow) {
        let count = snapshot.rows.count
        guard nearEnd.contains(row.url), requested != count else { return }
        requested = count
        rust.library(.loadMore(loaded: UInt32(count)))
    }

    func copy(_ urls: [String]) {
        let urls = urls.filter { !$0.isEmpty }
        guard !urls.isEmpty else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(urls.joined(separator: "\n"), forType: .string)
    }

    /// The selected or clicked pages' URLs in the list's order (site headings have none).
    func ordered(_ ids: Set<String>) -> [String] {
        snapshot.rows.filter { $0.pages == nil && ids.contains($0.id) }.map(\.url)
    }

    /// The site of the first selected or clicked heading.
    func headingSite(_ ids: Set<String>) -> String? {
        snapshot.rows.first { $0.pages != nil && ids.contains($0.id) }?.title
    }
}

struct LibraryScreen: View {
    @Bindable var model: LibraryModel
    @State private var columns = TableColumnCustomization<LibraryRow>()
    @State private var loadedColumns = false

    private var history: Bool { model.snapshot.kind == .history }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: Spacing.medium) {
                SearchField(
                    history ? L10n.librarySearchHistory : L10n.librarySearchBookmarks,
                    text: $model.query,
                    clearLabel: L10n.windowSearchFieldClear,
                    placeholder: history ? L10n.librarySearchHistory : L10n.librarySearchBookmarks,
                    onMake: { field in
                        if model.searchField == nil {
                            model.searchField = field
                            DispatchQueue.main.async { field.window?.makeFirstResponder(field) }
                        }
                    }
                )
                if history {
                    Picker(L10n.libraryHistory, selection: Binding { model.snapshot.period } set: { model.rust.library(.setPeriod(period: $0)) }) {
                        Text(L10n.libraryPeriodToday).tag(HistoryPeriod.today)
                        Text(L10n.libraryPeriodYesterday).tag(HistoryPeriod.yesterday)
                        Text(L10n.libraryPeriodWeek).tag(HistoryPeriod.lastWeek)
                        Text(L10n.libraryPeriodAll).tag(HistoryPeriod.all)
                    }
                    .labelsHidden()
                    .fixedSize()
                }
            }
            .padding(Spacing.medium)
            // A new search, period or grouping makes a new table at the top: diffing tens of
            // thousands of rows against the old list takes seconds.
            table
                .id(model.snapshot.generation)
            if history {
                HStack(spacing: Spacing.medium) {
                    Toggle(L10n.libraryGroupBySite, isOn: Binding { model.snapshot.grouped } set: { model.rust.library(.setGroupedBySite(on: $0)) })
                        .toggleStyle(.checkbox)
                    Spacer()
                    Button(L10n.libraryClearHistory) { model.rust.library(.clearHistory) }
                        .buttonStyle(.normal)
                }
                .padding(.horizontal, Spacing.medium)
                .frame(height: LibraryLayout.bottomBar)
            }
        }
        .background(ColorRole.window)
        .onChange(of: model.query) { model.rust.library(.search(query: model.query)) }
        .onAppear(perform: loadColumns)
        .onChange(of: columns) { saveColumns() }
    }

    private var table: some View {
        Table(of: LibraryRow.self, selection: $model.selection, columnCustomization: $columns) {
            TableColumn(history ? L10n.libraryColumnTitle : L10n.libraryColumnName) { row in
                if let pages = row.pages {
                    Text(L10n.librarySiteGroup(site: row.title, count: Int(pages)))
                        .fontWeight(.bold)
                        .lineLimit(1)
                        .accessibilityAddTraits(.isHeader)
                } else {
                    Text(row.title.isEmpty ? row.url : row.title)
                        .lineLimit(1)
                        .help(row.title.isEmpty ? row.url : row.title)
                        .onAppear { model.rowAppeared(row) }
                }
            }
            .width(min: LibraryLayout.minColumn, ideal: LibraryLayout.title)
            .customizationID("title")
            TableColumn(L10n.libraryColumnUrl) { row in
                Text(row.pages == nil ? row.url : "")
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .foregroundStyle(ColorRole.secondaryText)
                    .help(row.url)
            }
            .width(min: LibraryLayout.minColumn, ideal: history ? LibraryLayout.url : LibraryLayout.bookmarkURL)
            .customizationID("url")
            if history {
                TableColumn(L10n.libraryColumnTime) { row in
                    Text(row.pages == nil ? model.formatter.string(from: Date(timeIntervalSince1970: TimeInterval(row.time))) : "")
                        .lineLimit(1)
                        .foregroundStyle(ColorRole.secondaryText)
                }
                .width(min: LibraryLayout.minColumn, ideal: LibraryLayout.time)
                .customizationID("time")
            }
        } rows: {
            ForEach(model.snapshot.rows) { TableRow($0) }
        }
        .tableStyle(.inset(alternatesRowBackgrounds: true))
        .contextMenu(forSelectionType: String.self) { ids in
            menu(model.ordered(ids), site: model.headingSite(ids))
        } primaryAction: { ids in
            model.rust.library(.open(urls: model.ordered(ids)))
        }
    }

    /// The rows' menu; on a site heading, only deleting the site's history does something.
    @ViewBuilder private func menu(_ urls: [String], site: String?) -> some View {
        if !urls.isEmpty || site != nil {
            Group {
                Button(L10n.libraryOpenInNewTab) { model.rust.library(.open(urls: urls)) }
                Button(L10n.libraryCopyUrl) { model.copy(urls) }
            }
            .disabled(urls.isEmpty)
            Divider()
            if history {
                Button(L10n.libraryDeleteFromHistory) { model.rust.library(.delete(urls: urls)) }
                    .disabled(urls.isEmpty)
                Button(L10n.libraryDeleteSiteHistory) {
                    if let site {
                        model.rust.library(.deleteSite(site: site))
                    } else if let url = urls.first {
                        model.rust.library(.deleteSiteOfPage(url: url))
                    }
                }
            } else {
                Button(L10n.libraryRenameRow) { model.rust.library(.rename(url: urls[0])) }
                Divider()
                Button(L10n.libraryDeleteFromBookmarks) { model.rust.library(.delete(urls: urls)) }
            }
        }
    }

    private func loadColumns() {
        if let saved = model.snapshot.columns?.data(using: .utf8),
           let decoded = try? JSONDecoder().decode(TableColumnCustomization<LibraryRow>.self, from: saved) {
            columns = decoded
        }
        loadedColumns = true
    }

    private func saveColumns() {
        guard loadedColumns, let data = try? JSONEncoder().encode(columns), let text = String(data: data, encoding: .utf8) else { return }
        model.rust.library(.saveColumns(columns: text))
    }
}

private enum LibraryLayout {
    /// The bar under the history list.
    static let bottomBar: CGFloat = 44
    /// The columns' starting widths, and the narrowest a column can be made.
    static let title: CGFloat = 300
    static let url: CGFloat = 220
    static let bookmarkURL: CGFloat = 350
    static let time: CGFloat = 130
    static let minColumn: CGFloat = 60
}

/// Makes the History or Bookmarks screen for view `view` from a JSON `LibrarySnapshot`; returns a
/// +1 retained NSView, or null if the snapshot cannot be read.
@_cdecl("noctis_ui_library_view")
public func noctisUILibraryView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let snapshot = decode(LibrarySnapshot.self, json, len) else { return nil }
    let model = LibraryModel(snapshot: snapshot, rust: RustBridge(view: view))
    let host = SwiftScreenHost(viewID: view, model: model, rebuildsOnAppearance: false, measures: false, apply: { model, json, len in
        if let snapshot = decode(LibrarySnapshot.self, json, len) { model.apply(snapshot) }
    }, content: { LibraryScreen(model: $0).accessibilityPreview(debugAccessibility) })
    return Unmanaged.passRetained(host as NSView).toOpaque()
}
