// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import SwiftUI

extension LibraryRow: Identifiable {
    public var id: String { url }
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
        let shown = Set(snapshot.grouped ? snapshot.sites.flatMap { $0.rows.map(\.url) } : snapshot.rows.map(\.url))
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

    /// The selected or clicked rows' URLs in the list's order.
    func ordered(_ ids: Set<String>) -> [String] {
        let rows = snapshot.grouped ? snapshot.sites.flatMap(\.rows) : snapshot.rows
        return rows.map(\.url).filter(ids.contains)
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
            ScrollViewReader { proxy in
                table
                    .onChange(of: model.snapshot.generation) {
                        if let first = firstID { proxy.scrollTo(first, anchor: .top) }
                    }
            }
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

    private var firstID: String? {
        model.snapshot.grouped ? model.snapshot.sites.first?.rows.first?.url : model.snapshot.rows.first?.url
    }

    private var table: some View {
        Table(of: LibraryRow.self, selection: $model.selection, columnCustomization: $columns) {
            TableColumn(history ? L10n.libraryColumnTitle : L10n.libraryColumnName) { row in
                Text(row.title.isEmpty ? row.url : row.title)
                    .lineLimit(1)
                    .help(row.title.isEmpty ? row.url : row.title)
                    .onAppear { model.rowAppeared(row) }
            }
            .width(min: LibraryLayout.minColumn, ideal: LibraryLayout.title)
            .customizationID("title")
            TableColumn(L10n.libraryColumnUrl) { row in
                Text(row.url)
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .foregroundStyle(ColorRole.secondaryText)
                    .help(row.url)
            }
            .width(min: LibraryLayout.minColumn, ideal: history ? LibraryLayout.url : LibraryLayout.bookmarkURL)
            .customizationID("url")
            if history {
                TableColumn(L10n.libraryColumnTime) { row in
                    Text(model.formatter.string(from: Date(timeIntervalSince1970: TimeInterval(row.time))))
                        .lineLimit(1)
                        .foregroundStyle(ColorRole.secondaryText)
                }
                .width(min: LibraryLayout.minColumn, ideal: LibraryLayout.time)
                .customizationID("time")
            }
        } rows: {
            if model.snapshot.grouped {
                ForEach(model.snapshot.sites, id: \.site) { site in
                    Section {
                        ForEach(site.rows) { TableRow($0) }
                    } header: {
                        Text(L10n.librarySiteGroup(site: site.site, count: site.rows.count))
                            .fontWeight(.bold)
                            .contextMenu {
                                Button(L10n.libraryDeleteSiteHistory) { model.rust.library(.deleteSite(site: site.site)) }
                            }
                    }
                }
            } else {
                ForEach(model.snapshot.rows) { TableRow($0) }
            }
        }
        .tableStyle(.inset(alternatesRowBackgrounds: true))
        .contextMenu(forSelectionType: String.self) { ids in
            menu(model.ordered(ids))
        } primaryAction: { ids in
            model.rust.library(.open(urls: model.ordered(ids)))
        }
    }

    @ViewBuilder private func menu(_ urls: [String]) -> some View {
        if !urls.isEmpty {
            Button(L10n.libraryOpenInNewTab) { model.rust.library(.open(urls: urls)) }
            Button(L10n.libraryCopyUrl) { model.copy(urls) }
            Divider()
            if history {
                Button(L10n.libraryDeleteFromHistory) { model.rust.library(.delete(urls: urls)) }
                Button(L10n.libraryDeleteSiteHistory) { model.rust.library(.deleteSiteOfPage(url: urls[0])) }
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
