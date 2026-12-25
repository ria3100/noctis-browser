// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import DesignSystem
import NoctisUIBridge
import SwiftUI

extension RustBridge {
    func sidebar(_ action: SidebarAction) {
        send(.sidebar(action: action))
    }
}

enum SidebarLayout {
    static let tabRowHeight: CGFloat = 32
    static let headerHeight: CGFloat = 28
    static let newTabRowHeight: CGFloat = 24
    /// Seconds after a header's click within which the list's update animates.
    static let clickAnimationWindow: TimeInterval = 0.5
    /// Where icons start in every row, so they line up with the compact sidebar's favicons.
    static let iconLeading: CGFloat = 10
    static let titleGap: CGFloat = Spacing.medium
    static let rowGap: CGFloat = Spacing.standard
    static let chevronSize: CGFloat = 9
    static let plusSize: CGFloat = 11
    static let dotSize: CGFloat = 7
    /// The dot's center from the row's trailing edge, where a tab row's close button sits.
    static let dotTrailing: CGFloat = 16
    static let closeTrailing: CGFloat = 5
    static let audioGap: CGFloat = Spacing.tight
    /// The title fades out over this width before the row's trailing controls.
    static let fadeWidth: CGFloat = 20
    static let clearInset: CGFloat = 24
    static let clearInsetWithAudio: CGFloat = 48
    static let compactCloseSize: CGFloat = 14
    static let compactCloseSymbolSize: CGFloat = 7
    static let unreadRingWidth: CGFloat = 1.5
    static let blinkDuration: Double = 0.8
    static let blinkMinOpacity: Double = 0.25
    /// A press on a space header that moves farther than this is not a click.
    static let clickSlop: CGFloat = 4
}

/// UI strings the rows use, looked up once.
@MainActor
enum SidebarText {
    static let closeTab = L10n.sidebarCloseTab
    static let unpinTab = L10n.sidebarUnpinTab
    static let mute = L10n.sidebarMediaMute
    static let unmute = L10n.sidebarMediaUnmute
    static let folder = L10n.sidebarFolder
    static let collapse = L10n.sidebarCollapse
    static let expand = L10n.sidebarExpand
    static let newTab = L10n.spacesNewTabRow
    static let webPage = L10n.sidebarWebPage
}

/// A row's identity across snapshots.
enum SidebarKey: Hashable {
    case space(String)
    case folder(String, String)
    case group(String, String)
    case tab(UInt64)
    case newTab(String)

    init(_ row: SidebarRow) {
        switch row {
        case let .space(space, _, _, _, _, _, _, _, _, _): self = .space(space)
        case let .folder(space, folder, _, _, _): self = .folder(space, folder)
        case let .group(space, host, _, _, _, _, _): self = .group(space, host)
        case let .tab(id, _, _): self = .tab(id)
        case let .newTab(space, _, _): self = .newTab(space)
        }
    }

    var target: SidebarTarget {
        switch self {
        case let .space(space): .space(space: space)
        case let .folder(space, folder): .folder(space: space, folder: folder)
        case let .group(space, host): .group(space: space, host: host)
        case let .tab(id): .tab(id: id)
        case let .newTab(space): .newTab(space: space)
        }
    }
}

/// Whether one row is under the pointer; kept per row so a hover change redraws only the two rows
/// it concerns.
@MainActor @Observable
final class SidebarRowState {
    var hovered = false
}

/// One tab row's content.
@MainActor @Observable
final class SidebarTabModel {
    var tab: SidebarTab
    init(_ tab: SidebarTab) { self.tab = tab }
}

/// What the list shows, kept from Rust's snapshots. Rows are redrawn only where they changed: a
/// title change touches one tab's model.
@MainActor @Observable
final class SidebarModel {
    private(set) var items: [SidebarItem] = []
    private(set) var compact = false
    @ObservationIgnored private(set) var tabs: [UInt64: SidebarTabModel] = [:]
    @ObservationIgnored private var states: [SidebarKey: SidebarRowState] = [:]
    @ObservationIgnored private(set) var icons: [UInt64: Image] = [:]
    /// Row frames in the list, top-left origin, for hover and menus. Laid out from the rows' known
    /// heights, as `SidebarStack` places them; they span the list's whole width.
    @ObservationIgnored private var frames: [SidebarKey: CGRect] = [:]
    /// The list's height, from the same known row heights.
    @ObservationIgnored private(set) var height: CGFloat = 0
    @ObservationIgnored private var hovered: SidebarKey?
    @ObservationIgnored private var seq: UInt64 = 0
    /// Until when the next whole-list update animates: set by a header's click, so only the change
    /// it brings animates, and cleared by that update.
    @ObservationIgnored private var animatesUntil: TimeInterval = 0
    let rust: RustBridge

    init(snapshot: SidebarSnapshot, rust: RustBridge) {
        self.rust = rust
        applyFull(snapshot)
    }

    func apply(_ update: SidebarUpdate) {
        switch update {
        case let .full(snapshot):
            guard snapshot.seq > seq else { return }
            let animates = ProcessInfo.processInfo.systemUptime < animatesUntil && !reduceMotion
            animatesUntil = 0
            let animation: Animation? = animates ? .easeInOut(duration: Motion.short) : nil
            withAnimation(animation) { applyFull(snapshot) }
        case let .tabs(change):
            guard change.seq > seq else { return }
            seq = change.seq
            readIcons(change.icons)
            for tab in change.tabs {
                tabs[tab.id]?.tab = tab
            }
        }
    }

    private func applyFull(_ snapshot: SidebarSnapshot) {
        seq = snapshot.seq
        readIcons(snapshot.icons)
        var next: [UInt64: SidebarTabModel] = [:]
        for tab in snapshot.tabs {
            if let model = tabs[tab.id] {
                if model.tab != tab { model.tab = tab }
                next[tab.id] = model
            } else {
                next[tab.id] = SidebarTabModel(tab)
            }
        }
        tabs = next
        let used = Set(snapshot.tabs.map(\.icon) + snapshot.rows.compactMap { row in
            if case let .group(_, _, _, _, icon, _, _) = row { icon } else { nil }
        })
        icons = icons.filter { used.contains($0.key) }
        let shown = snapshot.rows.filter { !Self.hidden($0, compact: snapshot.compact) }
        let keys = Set(shown.map(SidebarKey.init))
        states = states.filter { keys.contains($0.key) }
        if compact != snapshot.compact { compact = snapshot.compact }
        let items = Self.items(shown)
        if items != self.items {
            self.items = items
            (frames, height) = Self.frames(items)
        }
    }

    private static func frames(_ items: [SidebarItem]) -> ([SidebarKey: CGRect], CGFloat) {
        var frames: [SidebarKey: CGRect] = [:]
        var y: CGFloat = 0
        let row = { (top: CGFloat, height: CGFloat) in
            CGRect(x: 0, y: top, width: .greatestFiniteMagnitude, height: height)
        }
        for (index, item) in items.enumerated() {
            if index > 0 { y += item.gap }
            if case let .pair(left, right) = item {
                let height = SidebarLayout.tabRowHeight
                frames[.tab(left)] = row(y, height)
                frames[.tab(right)] = row(y + height + SidebarLayout.rowGap, height)
            } else {
                frames[item.id] = row(y, item.height)
            }
            y += item.height
        }
        return (frames, y)
    }

    private func readIcons(_ sent: [SidebarIcon]) {
        for icon in sent {
            guard let data = Data(base64Encoded: icon.png), let image = NSImage(data: data) else { continue }
            icons[icon.key] = Image(nsImage: image)
        }
    }

    private static func hidden(_ row: SidebarRow, compact: Bool) -> Bool {
        switch row {
        case let .space(_, _, _, _, _, _, _, _, hidden, _): hidden
        case let .folder(_, _, _, _, hidden): hidden
        case let .group(_, _, _, _, _, _, hidden): hidden
        case let .tab(_, hidden, _): hidden
        // The narrow sidebar has no room for it.
        case let .newTab(_, _, hidden): hidden || compact
        }
    }

    /// The shown rows, with the Split View pair as one item.
    private static func items(_ rows: [SidebarRow]) -> [SidebarItem] {
        var items: [SidebarItem] = []
        var index = 0
        while index < rows.count {
            let row = rows[index]
            if case let .tab(id, _, 1) = row, index + 1 < rows.count, case let .tab(right, _, 2) = rows[index + 1] {
                items.append(.pair(left: id, right: right))
                index += 2
                continue
            }
            items.append(.row(row))
            index += 1
        }
        return items
    }

    func state(_ key: SidebarKey) -> SidebarRowState {
        if let state = states[key] { return state }
        let state = SidebarRowState()
        states[key] = state
        return state
    }

    func icon(_ key: UInt64) -> Image? { key == 0 ? nil : icons[key] }

    /// Marks the row at `point` (in the list, or nil when the pointer is not over it) as hovered.
    func hover(at point: CGPoint?) {
        let key = point.flatMap(row(at:))
        guard key != hovered else { return }
        if let hovered { states[hovered]?.hovered = false }
        hovered = key
        if let key { state(key).hovered = true }
    }

    func row(at point: CGPoint) -> SidebarKey? {
        frames.first { $0.value.contains(point) }?.key
    }

    /// Sends a header's click; the change it brings animates.
    func toggle(_ action: SidebarAction) {
        animatesUntil = ProcessInfo.processInfo.systemUptime + SidebarLayout.clickAnimationWindow
        rust.sidebar(action)
    }

    func showMenu(_ target: SidebarTarget, at point: CGPoint) {
        rust.sidebar(.menu(target: target, x: point.x, y: point.y))
    }

    /// Opens a row's menu below its leading edge, as VoiceOver's Show Menu does.
    func showMenu(of key: SidebarKey) {
        let frame = frames[key] ?? .zero
        showMenu(key.target, at: CGPoint(x: frame.minX, y: frame.maxY))
    }

    var reduceMotion: Bool {
        NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
    }
}

/// One entry of the list: a row, or the two tabs of the Split View pair drawn on one backdrop.
enum SidebarItem: Hashable, Identifiable {
    case row(SidebarRow)
    case pair(left: UInt64, right: UInt64)

    var id: SidebarKey {
        switch self {
        case let .row(row): SidebarKey(row)
        case let .pair(left, _): .tab(left)
        }
    }

    var isHeader: Bool {
        if case .row(.space) = self { true } else { false }
    }

    var height: CGFloat {
        switch self {
        case .pair: SidebarLayout.tabRowHeight * 2 + SidebarLayout.rowGap
        case .row(.tab): SidebarLayout.tabRowHeight
        case .row(.newTab): SidebarLayout.newTabRowHeight
        case .row(.space), .row(.folder), .row(.group): SidebarLayout.headerHeight
        }
    }

    /// The gap above it: a space header's own, the list's spacing otherwise.
    var gap: CGFloat {
        if case let .row(.space(_, _, _, _, _, _, _, _, _, gap)) = self { gap } else { SidebarLayout.rowGap }
    }
}

/// The sidebar's list of spaces, folders, site groups and tabs, drawn inside the scroll view Rust
/// owns.
struct SidebarList: View {
    let model: SidebarModel

    var body: some View {
        SidebarStack {
            ForEach(model.items) { item in
                SidebarItemView(model: model, item: item)
                    .layoutValue(key: SidebarStack.Height.self, value: item.height)
                    .layoutValue(key: SidebarStack.Gap.self, value: item.gap)
                    .transition(.opacity)
            }
        }
        // Rows narrower than their content (in the compact sidebar) never widen the list.
        .frame(minWidth: 0, maxWidth: .infinity, alignment: .topLeading)
        .accessibilityPreview(debugAccessibility)
    }
}

/// Stacks rows of known heights without measuring them, so a change in one row (a title) does not
/// lay out the other two hundred.
struct SidebarStack: Layout {
    struct Height: LayoutValueKey {
        static let defaultValue: CGFloat = 0
    }

    struct Gap: LayoutValueKey {
        static let defaultValue: CGFloat = 0
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout Void) -> CGSize {
        var height: CGFloat = 0
        for (index, subview) in subviews.enumerated() {
            height += subview[Height.self] + (index == 0 ? 0 : subview[Gap.self])
        }
        return CGSize(width: proposal.width ?? 0, height: height)
    }

    func explicitAlignment(
        of guide: HorizontalAlignment, in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews,
        cache: inout Void
    ) -> CGFloat? {
        nil
    }

    func explicitAlignment(
        of guide: VerticalAlignment, in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews,
        cache: inout Void
    ) -> CGFloat? {
        nil
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout Void) {
        var y = bounds.minY
        for (index, subview) in subviews.enumerated() {
            if index > 0 { y += subview[Gap.self] }
            let height = subview[Height.self]
            subview.place(
                at: CGPoint(x: bounds.minX, y: y), anchor: .topLeading,
                proposal: ProposedViewSize(width: bounds.width, height: height)
            )
            y += height
        }
    }
}

private struct SidebarItemView: View {
    let model: SidebarModel
    let item: SidebarItem

    var body: some View {
        switch item {
        case let .pair(left, right):
            VStack(spacing: SidebarLayout.rowGap) {
                tab(left)
                tab(right)
            }
            .background {
                RoundedRectangle.rounded(Radius.row)
                    .fill(Fill.hover)
                    .strokeBorder(Fill.border, lineWidth: 1)
            }
        case let .row(row):
            switch row {
            case let .space(space, name, initial, collapsible, collapsed, current, dot, mark, _, _):
                SpaceHeaderRow(
                    model: model, space: space, name: name, initial: initial, collapsible: collapsible,
                    collapsed: collapsed, current: current, dot: dot, mark: mark
                )
            case let .folder(space, folder, name, collapsed, _):
                FolderHeaderRow(model: model, space: space, folder: folder, name: name, collapsed: collapsed)
            case let .group(space, host, name, count, icon, collapsed, _):
                GroupHeaderRow(
                    model: model, space: space, host: host, name: name, count: count, icon: icon, collapsed: collapsed
                )
            case let .tab(id, _, _):
                tab(id)
            case let .newTab(space, name, _):
                NewTabRow(model: model, space: space, name: name)
            }
        }
    }

    @ViewBuilder private func tab(_ id: UInt64) -> some View {
        if let tab = model.tabs[id] {
            TabRow(model: model, tab: tab, state: model.state(.tab(id)))
        }
    }
}

private extension View {
    /// The fill of a row that can be clicked: the hover fill under the pointer, the selected fill
    /// when selected.
    func rowFill(hovered: Bool, selected: Bool = false) -> some View {
        background {
            let shape = RoundedRectangle.rounded(Radius.row)
            if selected { shape.fill(Fill.selected) }
            if hovered { shape.fill(Fill.hover) }
        }
    }
}

/// A press that acts once when the button goes down, as AppKit rows do; ⌃-click is left for the
/// menu.
private struct PressModifier: ViewModifier {
    let action: () -> Void
    @GestureState private var pressed = false

    func body(content: Content) -> some View {
        content.gesture(
            DragGesture(minimumDistance: 0)
                .updating($pressed) { _, pressed, _ in
                    guard !pressed else { return }
                    pressed = true
                    guard !NSEvent.modifierFlags.contains(.control) else { return }
                    action()
                }
        )
    }
}

/// Blends text and symbols with the sidebar's backdrop as AppKit's vibrant labels and images do,
/// so they are as dark (in the light theme) or as light (in the dark theme) as theirs.
private struct SidebarInk: ViewModifier {
    @Environment(\.colorScheme) private var scheme

    func body(content: Content) -> some View {
        content.blendMode(scheme == .dark ? .plusLighter : .plusDarker)
    }
}

private extension View {
    func sidebarInk() -> some View {
        modifier(SidebarInk())
    }

    func onPress(_ action: @escaping () -> Void) -> some View {
        modifier(PressModifier(action: action))
    }
}

private struct TabRow: View {
    let model: SidebarModel
    let tab: SidebarTabModel
    let state: SidebarRowState

    var body: some View {
        let content = tab.tab
        let compact = model.compact
        let hovered = state.hovered
        let busy = !hovered && content.busy
        let showsClose = hovered || (content.pinned && !busy)
        let showsAudio = content.muted || content.playing
        let inset: CGFloat = showsAudio ? SidebarLayout.clearInsetWithAudio
            : (showsClose || busy) ? SidebarLayout.clearInset : 0
        ZStack(alignment: .leading) {
            Color.clear
                .contentShape(Rectangle())
                .onPress { model.rust.sidebar(.selectTab(id: content.id)) }
            HStack(spacing: SidebarLayout.titleGap) {
                favicon(content)
                if !compact {
                    FadingText(content.label, clearInset: inset)
                }
            }
            .padding(.leading, compact ? SidebarLayout.iconLeading : content.indent)
            .allowsHitTesting(false)
            if !compact {
                HStack(spacing: SidebarLayout.audioGap) {
                    Spacer(minLength: 0)
                    if showsAudio {
                        IconButton(
                            content.muted ? SidebarText.unmute : SidebarText.mute,
                            symbol: content.muted ? "speaker.slash.fill" : "speaker.wave.2.fill"
                        ) { model.rust.sidebar(.toggleMute(id: content.id)) }
                        .sidebarInk()
                    }
                    ZStack {
                        if busy {
                            BlinkingDot(color: Color(nsColor: .systemYellow))
                        }
                        if showsClose {
                            IconButton(
                                content.pinned ? SidebarText.unpinTab : SidebarText.closeTab,
                                symbol: content.pinned ? "pin.fill" : "xmark"
                            ) {
                                model.rust.sidebar(content.pinned ? .unpinTab(id: content.id) : .closeTab(id: content.id))
                            }
                            .sidebarInk()
                        }
                    }
                    .frame(width: Sizing.iconButton)
                }
                .padding(.trailing, SidebarLayout.closeTrailing)
            }
            if compact && hovered && !content.pinned {
                CompactCloseBadge { model.rust.sidebar(.closeTab(id: content.id)) }
                    .offset(
                        x: SidebarLayout.iconLeading - SidebarLayout.compactCloseSize / 2,
                        y: -Sizing.icon / 2
                    )
            }
        }
        .frame(height: SidebarLayout.tabRowHeight)
        .frame(maxWidth: .infinity)
        .rowFill(hovered: hovered, selected: content.active)
        .clipShape(RoundedRectangle.rounded(Radius.row))
        .help(content.label)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(content.label)
        .accessibilityAddTraits(content.active ? [.isButton, .isSelected] : .isButton)
        .accessibilityAction { model.rust.sidebar(.selectTab(id: content.id)) }
        .accessibilityAction(.showMenu) { model.showMenu(of: .tab(content.id)) }
        .accessibilityAction(named: content.pinned ? SidebarText.unpinTab : SidebarText.closeTab) {
            model.rust.sidebar(content.pinned ? .unpinTab(id: content.id) : .closeTab(id: content.id))
        }
    }

    @ViewBuilder private func favicon(_ content: SidebarTab) -> some View {
        Group {
            if let image = model.icon(content.icon) {
                image.resizable().scaledToFit()
            } else {
                Image(systemName: "globe")
                    .foregroundStyle(ColorRole.secondaryText)
                    .sidebarInk()
                    .accessibilityLabel(SidebarText.webPage)
            }
        }
        .frame(width: Sizing.icon, height: Sizing.icon)
    }
}

/// A one-line title that runs under the row's trailing controls and fades out before them.
private struct FadingText: View {
    let text: String
    let clearInset: CGFloat

    init(_ text: String, clearInset: CGFloat) {
        self.text = text
        self.clearInset = clearInset
    }

    var body: some View {
        Text(text)
            .textRole(.listRow)
            .lineLimit(1)
            .fixedSize(horizontal: true, vertical: false)
            .frame(maxWidth: .infinity, alignment: .leading)
            .clipped()
            .padding(.trailing, SidebarLayout.closeTrailing)
            .mask {
                HStack(spacing: 0) {
                    Rectangle()
                    LinearGradient(colors: [.black, .clear], startPoint: .leading, endPoint: .trailing)
                        .frame(width: SidebarLayout.fadeWidth)
                    Color.clear.frame(width: clearInset)
                }
            }
            .sidebarInk()
    }
}

/// The close button of the compact sidebar, over the favicon's top-leading corner.
private struct CompactCloseBadge: View {
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: "xmark")
                .font(.system(size: SidebarLayout.compactCloseSymbolSize, weight: .bold))
                .foregroundStyle(ColorRole.text)
                .frame(width: SidebarLayout.compactCloseSize, height: SidebarLayout.compactCloseSize)
                .background(ColorRole.window, in: Circle())
                .overlay(Circle().strokeBorder(Fill.border, lineWidth: 0.5))
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .help(SidebarText.closeTab)
        .accessibilityLabel(SidebarText.closeTab)
    }
}

/// A 7-point dot: yellow and blinking while something works, the accent color when something
/// needs attention, a ring for unread notifications.
private struct StatusDot: View {
    let dot: SidebarDot

    var body: some View {
        switch dot {
        case .busy: BlinkingDot(color: Color(nsColor: .systemYellow))
        case .attention: Circle().fill(ColorRole.accent).frame(width: SidebarLayout.dotSize, height: SidebarLayout.dotSize)
        case .unread:
            Circle()
                .strokeBorder(ColorRole.secondaryText, lineWidth: SidebarLayout.unreadRingWidth)
                .frame(width: SidebarLayout.dotSize, height: SidebarLayout.dotSize)
                .sidebarInk()
        case .none: Color.clear.frame(width: SidebarLayout.dotSize, height: SidebarLayout.dotSize)
        }
    }
}

private struct BlinkingDot: View {
    let color: Color
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var dim = false

    var body: some View {
        Circle()
            .fill(color)
            .frame(width: SidebarLayout.dotSize, height: SidebarLayout.dotSize)
            .opacity(dim ? SidebarLayout.blinkMinOpacity : 1)
            .onAppear {
                guard !reduceMotion else { return }
                withAnimation(.easeInOut(duration: SidebarLayout.blinkDuration).repeatForever(autoreverses: true)) {
                    dim = true
                }
            }
    }
}

/// Points right when collapsed and turns a quarter to point down when open.
private struct Chevron: View {
    let collapsed: Bool
    let size: CGFloat?
    let weight: Font.Weight
    let color: Color

    var body: some View {
        Image(systemName: "chevron.right")
            .font(size.map { .system(size: $0, weight: weight) } ?? TextRole.body.font(weight))
            .foregroundStyle(color)
            .sidebarInk()
            .rotationEffect(.degrees(collapsed ? 0 : 90))
    }
}

private struct SpaceHeaderRow: View {
    let model: SidebarModel
    let space: String
    let name: String
    let initial: String
    let collapsible: Bool
    let collapsed: Bool
    let current: Bool
    let dot: SidebarDot
    let mark: SidebarDot

    var body: some View {
        let state = model.state(.space(space))
        let compact = model.compact
        let color = collapsible && current ? ColorRole.text : ColorRole.secondaryText
        let help = collapsed ? L10n.spacesExpand(name: name) : L10n.spacesCollapse(name: name)
        Group {
            if compact {
                Text(initial)
                    .textRole(.body, weight: .semibold)
                    .foregroundStyle(color)
                    .sidebarInk()
                    .frame(width: Sizing.icon)
                    .overlay(alignment: .topTrailing) {
                        if mark != .none {
                            StatusDot(dot: mark)
                                .offset(x: SidebarLayout.dotSize / 2, y: -SidebarLayout.dotSize / 2)
                        }
                    }
            } else {
                HStack(spacing: Spacing.small) {
                    Text(name)
                        .textRole(.body)
                        .foregroundStyle(color)
                        .sidebarInk()
                        .lineLimit(1)
                        .truncationMode(.tail)
                    if collapsible {
                        Chevron(collapsed: collapsed, size: SidebarLayout.chevronSize, weight: .semibold, color: color)
                    }
                    Spacer(minLength: Spacing.standard)
                    // Room for the dot is kept when it does not show, so the name never moves.
                    StatusDot(dot: dot)
                        .padding(.trailing, SidebarLayout.dotTrailing - SidebarLayout.dotSize / 2)
                }
            }
        }
        .padding(.leading, SidebarLayout.iconLeading)
        .frame(height: SidebarLayout.headerHeight)
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(Rectangle())
        .rowFill(hovered: collapsible && state.hovered)
        .gesture(
            DragGesture(minimumDistance: 0).onEnded { value in
                let moved = hypot(value.translation.width, value.translation.height)
                guard collapsible, moved <= SidebarLayout.clickSlop, state.hovered else { return }
                model.toggle(.toggleSpace(space: space))
            }
        )
        .help(collapsible ? help : name)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(L10n.spacesHeaderAccessibility(name: name))
        .accessibilityHint(collapsible ? help : "")
        .accessibilityAddTraits(current ? [.isButton, .isSelected] : .isButton)
        .accessibilityAction {
            if collapsible { model.toggle(.toggleSpace(space: space)) }
        }
        .accessibilityAction(.showMenu) { model.showMenu(of: .space(space)) }
    }
}

private struct FolderHeaderRow: View {
    let model: SidebarModel
    let space: String
    let folder: String
    let name: String
    let collapsed: Bool

    var body: some View {
        HeaderRowLayout(model: model, key: .folder(space, folder), collapsed: collapsed) {
            Image(systemName: "folder")
                .foregroundStyle(ColorRole.secondaryText)
                .sidebarInk()
                .frame(width: Sizing.icon)
                .accessibilityLabel(SidebarText.folder)
        } title: {
            Text(name)
        } detail: {
            EmptyView()
        } toggle: {
            model.toggle(.toggleFolder(space: space, folder: folder))
        }
        .help(name)
        .accessibilityLabel(name)
    }
}

private struct GroupHeaderRow: View {
    let model: SidebarModel
    let space: String
    let host: String
    let name: String
    let count: UInt32
    let icon: UInt64
    let collapsed: Bool

    var body: some View {
        let tooltip = L10n.sidebarSiteStackTooltip(name: name, count: Int(count), host: host)
        HeaderRowLayout(model: model, key: .group(space, host), collapsed: collapsed) {
            Group {
                if let image = model.icon(icon) {
                    image.resizable().scaledToFit()
                } else {
                    Image(systemName: "globe").foregroundStyle(ColorRole.secondaryText).sidebarInk()
                }
            }
            .frame(width: Sizing.icon, height: Sizing.icon)
        } title: {
            Text(name)
        } detail: {
            Text(String(count))
                .textRole(.body)
                .foregroundStyle(ColorRole.tertiaryText)
                .sidebarInk()
        } toggle: {
            model.toggle(.toggleGroup(space: space, host: host))
        }
        .help(tooltip)
        .accessibilityLabel(tooltip)
    }
}

/// A folder's or site group's header: icon, name, a detail and a chevron, clicked on press.
private struct HeaderRowLayout<Icon: View, Title: View, Detail: View>: View {
    let model: SidebarModel
    let key: SidebarKey
    let collapsed: Bool
    @ViewBuilder let icon: Icon
    @ViewBuilder let title: Title
    @ViewBuilder let detail: Detail
    let toggle: () -> Void

    var body: some View {
        let state = model.state(key)
        Group {
            if model.compact {
                icon
            } else {
                HStack(spacing: Spacing.standard) {
                    icon
                        .padding(.trailing, SidebarLayout.titleGap - Spacing.standard)
                    title
                        .textRole(.listRow)
                        .foregroundStyle(ColorRole.secondaryText)
                        .sidebarInk()
                        .lineLimit(1)
                        .truncationMode(.tail)
                    detail
                    Chevron(collapsed: collapsed, size: nil, weight: .regular, color: ColorRole.tertiaryText)
                    Spacer(minLength: 0)
                }
                .padding(.trailing, Spacing.standard)
            }
        }
        .padding(.leading, SidebarLayout.iconLeading)
        .frame(height: SidebarLayout.headerHeight)
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(Rectangle())
        .rowFill(hovered: state.hovered)
        .clipped()
        .onPress(toggle)
        .accessibilityElement(children: .ignore)
        .accessibilityHint(collapsed ? SidebarText.expand : SidebarText.collapse)
        .accessibilityAddTraits(.isButton)
        .accessibilityAction { toggle() }
        .accessibilityAction(.showMenu) { model.showMenu(of: key) }
    }
}

private struct NewTabRow: View {
    let model: SidebarModel
    let space: String
    let name: String

    var body: some View {
        let state = model.state(.newTab(space))
        let color = state.hovered ? ColorRole.text : ColorRole.secondaryText
        let label = L10n.spacesNewTabInNamedSpace(name: name)
        Button {
            model.rust.sidebar(.newTab(space: space))
        } label: {
            HStack(spacing: SidebarLayout.titleGap) {
                Image(systemName: "plus")
                    .font(.system(size: SidebarLayout.plusSize))
                    .frame(width: Sizing.icon)
                Text(SidebarText.newTab)
                    .textRole(.body)
                    .lineLimit(1)
                    .truncationMode(.tail)
                Spacer(minLength: 0)
            }
            .foregroundStyle(color)
            .sidebarInk()
            .padding(.leading, SidebarLayout.iconLeading)
            .padding(.trailing, Spacing.standard)
            .frame(height: SidebarLayout.newTabRowHeight)
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentShape(Rectangle())
            .rowFill(hovered: state.hovered)
        }
        .buttonStyle(.plain)
        .help(label)
        .accessibilityLabel(label)
        .accessibilityAction(.showMenu) { model.showMenu(of: .newTab(space)) }
    }
}

/// Hosts the list in the sidebar's scroll view. Tracks the pointer itself so the row under it is
/// right after rows move, scroll or another window comes over it, and opens Rust's menus.
final class SidebarHostingView: NSHostingView<SidebarList>, SnapshotReceiver {
    let viewID: UInt64
    let model: SidebarModel
    private var observers: [NSObjectProtocol] = []

    init(viewID: UInt64, model: SidebarModel) {
        self.viewID = viewID
        self.model = model
        super.init(rootView: SidebarList(model: model))
        // The height comes from the rows' known heights, so a row's change does not measure the list.
        sizingOptions = []
        // The sidebar decides the width; only the height comes from the rows.
        setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        setContentHuggingPriority(.defaultLow, for: .horizontal)
        let area = NSTrackingArea(
            rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .activeAlways, .inVisibleRect], owner: self
        )
        addTrackingArea(area)
        let center = NotificationCenter.default
        for name in [NSMenu.didEndTrackingNotification, NSWindow.didBecomeKeyNotification, NSWindow.didResignKeyNotification] {
            observers.append(center.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.refreshHover() }
            })
        }
    }

    @available(*, unavailable)
    required init(rootView: SidebarList) { fatalError() }

    override var intrinsicContentSize: NSSize {
        NSSize(width: NSView.noIntrinsicMetric, height: model.height)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { nil }

    isolated deinit {
        observers.forEach(NotificationCenter.default.removeObserver)
        noctis_ui_view_closed(viewID)
    }

    func receive(_ json: UnsafePointer<UInt8>?, _ len: Int) {
        guard let update = decode(SidebarUpdate.self, json, len) else { return }
        let height = model.height
        model.apply(update)
        if model.height != height { invalidateIntrinsicContentSize() }
        // Rows that moved under the still pointer count as hovered once laid out.
        DispatchQueue.main.async { [weak self] in self?.refreshHover() }
    }

    override func viewDidMoveToSuperview() {
        super.viewDidMoveToSuperview()
        guard let clip = enclosingScrollView?.contentView else { return }
        clip.postsBoundsChangedNotifications = true
        observers.append(NotificationCenter.default.addObserver(
            forName: NSView.boundsDidChangeNotification, object: clip, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.refreshHover() }
        })
    }

    override func mouseMoved(with event: NSEvent) {
        super.mouseMoved(with: event)
        refreshHover()
    }

    override func mouseEntered(with event: NSEvent) {
        super.mouseEntered(with: event)
        refreshHover()
    }

    override func mouseExited(with event: NSEvent) {
        super.mouseExited(with: event)
        refreshHover()
    }

    override func mouseDown(with event: NSEvent) {
        if event.modifierFlags.contains(.control) {
            showMenu(for: event)
            return
        }
        super.mouseDown(with: event)
    }

    override func rightMouseDown(with event: NSEvent) {
        showMenu(for: event)
    }

    override func menu(for event: NSEvent) -> NSMenu? { nil }

    private func showMenu(for event: NSEvent) {
        let point = listPoint(convert(event.locationInWindow, from: nil))
        model.showMenu(model.row(at: point)?.target ?? .list, at: point)
    }

    /// Recomputes the row under the pointer: none unless this window is the frontmost at the
    /// pointer and the point is in the part of the list that shows.
    func refreshHover() {
        guard let window, !isHidden else {
            model.hover(at: nil)
            return
        }
        let screenPoint = NSEvent.mouseLocation
        let frontmost = NSWindow.windowNumber(at: screenPoint, belowWindowWithWindowNumber: 0) == window.windowNumber
        let point = convert(window.convertPoint(fromScreen: screenPoint), from: nil)
        model.hover(at: frontmost && visibleRect.contains(point) ? listPoint(point) : nil)
    }

    private func listPoint(_ point: NSPoint) -> CGPoint {
        isFlipped ? point : CGPoint(x: point.x, y: bounds.height - point.y)
    }
}

/// Makes the sidebar's list for view `view` from a JSON `SidebarSnapshot`; returns a +1 retained
/// NSView, or null if the snapshot cannot be read.
@_cdecl("noctis_ui_sidebar_view")
public func noctisUISidebarView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let snapshot = decode(SidebarSnapshot.self, json, len) else { return nil }
    let model = SidebarModel(snapshot: snapshot, rust: RustBridge(view: view))
    let host = SidebarHostingView(viewID: view, model: model)
    host.translatesAutoresizingMaskIntoConstraints = false
    return Unmanaged.passRetained(host as NSView).toOpaque()
}
