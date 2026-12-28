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
    /// Seconds between scrolls while a drag rests past the top or bottom of the list.
    static let edgeScrollPeriod: TimeInterval = 0.05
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
    /// Vertical movement after which a press on a tab becomes a drag.
    static let dragThreshold: CGFloat = 4
    /// The dragged row's center this close to another row's center is over that row.
    static let mergeZone: CGFloat = tabRowHeight / 4
    /// Seconds a dragged tab rests over a row before dropping it there makes a folder, and how far
    /// the pointer may move meanwhile.
    static let folderDwell: TimeInterval = 0.3
    static let dwellSlop: CGFloat = 4
    /// The width at a row's trailing edge where a dragged tab is on its Split View button.
    static let splitZone: CGFloat = closeTrailing + Sizing.iconButton + Spacing.small
    /// How far past the list's ends the rows are still drawn.
    static let clipOverflow: CGFloat = 10000
    static let dropBorderWidth: CGFloat = 1
    /// The least width of a drop target's title, its fade included, beside the word for the drop;
    /// with less, the title is not drawn.
    static let dropTitleMinWidth: CGFloat = 40
    /// Opacity of the compact sidebar's dragged favicon over a row it can be dropped on.
    static let copyOpacityOnTarget: Double = 0.2
    /// Seconds a dropped tab waits for the list with its new folder before it settles anyway.
    static let settleLimit: TimeInterval = 1
    static let nameFieldHeight: CGFloat = 22
    /// Rows below a folder's header that are scrolled into view with it.
    static let revealedRows: CGFloat = 2
    /// Opacity of the header being dragged, left in its place, and of its copy while releasing
    /// would cancel.
    static let draggedHeaderOpacity: Double = 0.4
    static let cancellingOpacity: Double = 0.4
    static let markerHeight: CGFloat = 2
    /// Releasing farther than this outside the list's scroll view cancels a header drag.
    static let cancelDistance: CGFloat = 40
    static let escapeKeyCode: UInt16 = 53
    static let slideFrameInterval: TimeInterval = 1.0 / 120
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
    static let splitView = L10n.menuSplitView
    static let createFolder = L10n.sidebarFolderCreate
    static let moveIntoFolder = L10n.sidebarFolderMoveInto
    static let renameFolder = L10n.sidebarFolderRenameTitle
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
        case let .space(space, _, _, _, _, _, _, _, _, _, _): self = .space(space)
        case let .folder(space, folder, _, _, _): self = .folder(space, folder)
        case let .group(space, host, _, _, _, _, _): self = .group(space, host)
        case let .tab(id, _, _, _): self = .tab(id)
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
    /// The row is being dragged; its copy follows the pointer.
    var dragged = false
    /// A dragged tab can be dropped on it: its own buttons make room for the drop's.
    var dropTarget = false
    /// Just moved to a new folder with Reduce Motion on, about to fade in.
    var faded = false
}

/// What dropping the dragged tab now would do besides leaving it where it is, read only by the
/// cue drawn over the list.
@MainActor @Observable
final class SidebarDropCue {
    enum Kind: Equatable {
        case none
        case splitView
        case newFolder
        case intoFolder
    }

    var kind: Kind = .none
    /// The row (or the pair's two) the cue is on.
    var frame: CGRect = .zero
    /// The row the cue's icon and word are on, and how far its favicon is indented.
    var row: CGRect = .zero
    var indent: CGFloat = 0
    var rowWidth: CGFloat = 0
    /// The Split View button shows.
    var button = false
    /// The width at the row's trailing edge that its title stays out of.
    var inset: CGFloat = 0
}

/// A folder's name being edited in its header.
struct SidebarFolderEdit {
    let space: String
    let folder: String
    let original: String
    var text: String

    var key: SidebarKey { .folder(space, folder) }
}

/// Where the dragged row's copy is, read only by the copy.
@MainActor @Observable
final class SidebarDragState {
    var id: UInt64?
    /// The copy's top in the list.
    var top: CGFloat = 0
}

/// Lists sliding beside the sidebar's own while the space changes: their offsets from the list's
/// place and their opacity. The list itself is offset by `x`.
@MainActor @Observable
final class SidebarSlide {
    var x: CGFloat = 0
    var opacity: Double = 1
    private(set) var panes: [SidebarSlidePane] = []
    /// Following the fingers: moves place the panes beside the list.
    @ObservationIgnored private var following = false
    /// Bumped by every change, so a running animation stops for a newer one.
    @ObservationIgnored private var generation = 0
    @ObservationIgnored private var timer: Timer?
    /// Where the list is scrolled to, how much of it shows and how much taller the scroll view's
    /// document is than the list; the hosting view provides it.
    @ObservationIgnored var viewport: () -> (top: CGFloat, visible: CGFloat, extra: CGFloat) = { (0, 0, 0) }

    /// Starts following the fingers, with the lists before and after drawn as if scrolled to
    /// `previousTop` and `nextTop`.
    func begin(previous: SidebarModel?, next: SidebarModel?, width: CGFloat, previousTop: CGFloat, nextTop: CGFloat) {
        generation += 1
        timer?.invalidate()
        following = true
        x = 0
        opacity = 1
        let view = viewport()
        // Shifts a list down by how far the list is scrolled past where it would be scrolled to.
        let shift = { (model: SidebarModel, top: CGFloat) -> CGFloat in
            let bottom = max(model.height + view.extra - view.visible, 0)
            return view.top - min(max(top, 0), bottom)
        }
        panes = [
            previous.map { SidebarSlidePane(model: $0, beside: -width, y: shift($0, previousTop)) },
            next.map { SidebarSlidePane(model: $0, beside: width, y: shift($0, nextTop)) },
        ].compactMap(\.self)
    }

    func move(to offset: CGFloat) {
        guard following else { return }
        place(offset)
    }

    /// The fingers lifted: back into place, or with `old` (the list before the space switched,
    /// scrolled to `top`) on to `to` while the new list comes in from where its image was.
    func settle(from: CGFloat, to: CGFloat, old: SidebarModel?, top: CGFloat, duration: Double) {
        guard following else { return }
        following = false
        generation += 1
        guard let old else {
            animate(duration) { [self] progress in place(from + (to - from) * progress) }
            return
        }
        let pane = SidebarSlidePane(model: old, beside: 0, y: viewport().top - top)
        panes = [pane]
        x = from - to
        pane.x = from
        animate(duration) { [self] progress in
            x = (from - to) * (1 - progress)
            pane.x = from + (to - from) * progress
        }
    }

    /// The space changed in one step: `old` (scrolled to `top`) moves `distance` and fades out
    /// while the list comes in from the other side.
    func short(old: SidebarModel, top: CGFloat, by distance: CGFloat, duration: Double) {
        generation += 1
        following = false
        let pane = SidebarSlidePane(model: old, beside: 0, y: viewport().top - top)
        panes = [pane]
        animate(duration) { [self] progress in
            x = -distance * (1 - progress)
            opacity = progress
            pane.x = distance * progress
            pane.opacity = 1 - progress
        }
    }

    func end() {
        generation += 1
        following = false
        clear()
    }

    private func place(_ offset: CGFloat) {
        x = offset
        for pane in panes {
            pane.x = offset + pane.beside
        }
    }

    /// Calls `step` with the eased progress from 0 to 1 on every frame for `duration`, then
    /// clears the slide; a newer change stops it.
    private func animate(_ duration: Double, _ step: @escaping @MainActor (CGFloat) -> Void) {
        step(0)
        let generation = generation
        let start = CACurrentMediaTime()
        timer?.invalidate()
        let timer = Timer(timeInterval: SidebarLayout.slideFrameInterval, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, self.generation == generation else { return }
                let t = duration > 0 ? min((CACurrentMediaTime() - start) / duration, 1) : 1
                step(t < 0.5 ? 2 * t * t : 1 - pow(2 - 2 * t, 2) / 2)
                if t >= 1 { self.clear() }
            }
        }
        RunLoop.main.add(timer, forMode: .common)
        self.timer = timer
    }

    private func clear() {
        timer?.invalidate()
        timer = nil
        x = 0
        opacity = 1
        panes = []
    }
}

/// Another space's list, or the list before a switch, drawn `x` from the list's place.
@MainActor @Observable
final class SidebarSlidePane: Identifiable {
    let model: SidebarModel
    /// Its offset from the list while following the fingers.
    let beside: CGFloat
    /// Its offset down from the list, so it shows as scrolled to its own place.
    let y: CGFloat
    var x: CGFloat
    var opacity: Double = 1

    init(model: SidebarModel, beside: CGFloat, y: CGFloat) {
        self.model = model
        self.beside = beside
        self.y = y
        x = beside
    }
}

/// Where the dragged space header's copy and the marker are, read only by them.
@MainActor @Observable
final class SidebarHeaderDragState {
    var space: String?
    var top: CGFloat = 0
    /// The y of the border the space would go to, nil when it would stay.
    var marker: CGFloat?
    /// Releasing now would put the space back.
    var cancelling = false
}

/// Where a dragged tab can go, with the center its row (or header) has in the list.
private struct SidebarDropTarget {
    let center: CGFloat
    let target: Target

    enum Target: Equatable {
        case row(UInt64)
        case folder(String)
        case end
    }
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
    /// Each tab's space ("" in a window without spaces) and Split View partner.
    @ObservationIgnored private var spaceOfTab: [UInt64: String] = [:]
    @ObservationIgnored private var partnerOfTab: [UInt64: UInt64] = [:]
    /// The folder each tab in one is listed in.
    @ObservationIgnored private var folderOfTab: [UInt64: String] = [:]
    let drag = SidebarDragState()
    @ObservationIgnored private var dragGrab: CGFloat = 0
    let cue = SidebarDropCue()
    /// The row the cue is on.
    @ObservationIgnored private var cueTab: UInt64?
    /// The row the dragged tab rests over, since when the pointer was at `rest`.
    @ObservationIgnored private var dwellTab: UInt64?
    @ObservationIgnored private var dwellRest: CGPoint = .zero
    @ObservationIgnored private var dwell: Timer?
    @ObservationIgnored private var dragPoint: CGPoint = .zero
    @ObservationIgnored private var dragWidth: CGFloat = 0
    /// Dropped into a folder: the copy settles once the list with the tab there comes.
    @ObservationIgnored private var settling = false
    private(set) var editing: SidebarFolderEdit?
    @ObservationIgnored private weak var nameField: NSTextField?
    /// Tells the hosting view that a name's editing began or ended.
    @ObservationIgnored var onEditing: () -> Void = {}
    /// The drag was dropped, so Rust has already ended it.
    @ObservationIgnored private var dropped = false
    /// A move was sent and its list has not come back yet.
    @ObservationIgnored private var movePending = false
    @ObservationIgnored private var profileOfSpace: [String: String] = [:]
    /// The spaces in the list's order.
    @ObservationIgnored private var spaceOrder: [String] = []
    let header = SidebarHeaderDragState()
    /// Whether the current press started a header drag, so releasing it is not a click even back
    /// where it began. Cleared when the next press goes down.
    @ObservationIgnored var pressStartedHeaderDrag = false
    /// The dragged header's profile's spaces when the drag began, and where it was among them.
    @ObservationIgnored private var headerOrder: [String] = []
    @ObservationIgnored private var headerFrom = 0
    @ObservationIgnored private var headerTo = 0
    @ObservationIgnored private var headerGrab: CGFloat = 0
    @ObservationIgnored private var seq: UInt64 = 0
    /// Until when the next whole-list update animates: set by a header's click, so only the change
    /// it brings animates, and cleared by that update.
    @ObservationIgnored private var animatesUntil: TimeInterval = 0
    /// How long the rows take to reach the last whole list; nil if they are there at once.
    @ObservationIgnored private(set) var motion: TimeInterval?
    let rust: RustBridge

    let slide = SidebarSlide()

    /// `icons` are the favicons known so far, for a copy of the list that a slide draws.
    init(snapshot: SidebarSnapshot, rust: RustBridge, icons: [UInt64: Image] = [:]) {
        self.rust = rust
        self.icons = icons
        applyFull(snapshot)
    }

    private func copy(_ snapshot: SidebarSnapshot) -> SidebarModel {
        SidebarModel(snapshot: snapshot, rust: rust, icons: icons)
    }

    func apply(_ update: SidebarUpdate) {
        switch update {
        case let .full(snapshot):
            guard snapshot.seq > seq else { return }
            // Rows shift into the room a dragged tab leaves.
            let animates = (ProcessInfo.processInfo.systemUptime < animatesUntil || drag.id != nil) && !reduceMotion
            animatesUntil = 0
            movePending = false
            motion = animates ? Motion.short : nil
            let animation: Animation? = animates ? .easeInOut(duration: Motion.short) : nil
            if settling, let id = drag.id, snapshot.rows.contains(where: { Self.puts($0, id, inFolderOtherThan: folderOfTab[id]) }) {
                motion = animates ? Motion.standard : nil
                settle(id, in: snapshot, animation)
            } else {
                withAnimation(animation) { applyFull(snapshot) }
            }
            refreshCue()
        case let .tabs(change):
            guard change.seq > seq else { return }
            seq = change.seq
            readIcons(change.icons)
            for tab in change.tabs {
                tabs[tab.id]?.tab = tab
            }
        case let .slideBegin(previous, next, width, previousTop, nextTop):
            hover(at: nil)
            slide.begin(previous: previous.map(copy), next: next.map(copy), width: width, previousTop: previousTop, nextTop: nextTop)
        case let .slideMove(offset):
            slide.move(to: offset)
        case let .slideSettle(from, to, old, top, duration):
            slide.settle(from: from, to: to, old: old.map(copy), top: top, duration: duration)
        case let .slideShort(old, top, sign, distance, duration):
            hover(at: nil)
            slide.short(old: copy(old), top: top, by: sign * distance, duration: duration)
        case .slideEnd:
            slide.end()
        case .revealSpace:
            break
        case let .editFolderName(space, folder):
            beginEdit(space: space, folder: folder)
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
        var space = ""
        var spaces: [UInt64: String] = [:]
        var partners: [UInt64: UInt64] = [:]
        var folders: [UInt64: String] = [:]
        var profiles: [String: String] = [:]
        var order: [String] = []
        var left: UInt64?
        for row in snapshot.rows {
            switch row {
            case let .space(id, _, _, _, _, _, _, _, _, _, profile):
                space = id
                profiles[id] = profile
                order.append(id)
            case let .tab(id, _, split, folder):
                spaces[id] = space
                if !folder.isEmpty { folders[id] = folder }
                if split == 1 { left = id }
                if split == 2, let left {
                    partners[left] = id
                    partners[id] = left
                }
            default: break
            }
        }
        spaceOfTab = spaces
        partnerOfTab = partners
        folderOfTab = folders
        profileOfSpace = profiles
        spaceOrder = order
        if let space = header.space, spacesOfProfile(of: space) != headerOrder { cancelHeaderDrag() }
        if let id = drag.id, next[id] == nil { clearDrag() }
        let used = Set(snapshot.tabs.map(\.icon) + snapshot.rows.compactMap { row in
            if case let .group(_, _, _, _, icon, _, _) = row { icon } else { nil }
        })
        icons = icons.filter { used.contains($0.key) }
        let shown = snapshot.rows.filter { !Self.hidden($0, compact: snapshot.compact) }
        let keys = Set(shown.map(SidebarKey.init))
        states = states.filter { keys.contains($0.key) }
        if let editing, !keys.contains(editing.key) || snapshot.compact { endEdit(commit: true) }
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
        case let .space(_, _, _, _, _, _, _, _, hidden, _, _): hidden
        case let .folder(_, _, _, _, hidden): hidden
        case let .group(_, _, _, _, _, _, hidden): hidden
        case let .tab(_, hidden, _, _): hidden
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
            if case let .tab(id, _, 1, _) = row, index + 1 < rows.count, case let .tab(right, _, 2, _) = rows[index + 1] {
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

    var dragging: Bool { drag.id != nil }

    /// The tab shown now, which a press is about to change.
    var activeTab: UInt64? {
        tabs.first { $0.value.tab.active }?.key
    }

    /// Starts dragging tab `id`, pressed at `point` in the list while `previous` was shown.
    func beginDrag(_ id: UInt64, pressedAt point: CGPoint, previous: UInt64?) {
        guard let frame = frames[.tab(id)], tabs[id] != nil else { return }
        rust.sidebar(.beginTabDrag(id: id, previous: previous ?? 0))
        hover(at: nil)
        dragGrab = point.y - frame.minY
        movePending = false
        dropped = false
        drag.top = frame.minY
        drag.id = id
        state(.tab(id)).dragged = true
    }

    /// Moves the dragged copy with the pointer at `point` in the list, `width` wide, clamped to the
    /// targets. Over a row's Split View button or resting over a row, dropping acts on that row;
    /// otherwise the tab moves to the nearest target.
    func continueDrag(at point: CGPoint, width: CGFloat) {
        guard !dropped, let id = drag.id, let frame = frames[.tab(id)] else { return }
        dragPoint = point
        dragWidth = width
        let targets = dropTargets(for: id)
        guard let top = targets.map(\.center).min(), let bottom = targets.map(\.center).max() else { return }
        let half = frame.height / 2
        let y = min(max(point.y - dragGrab, top - half), bottom - half)
        drag.top = y
        refreshCue()
        guard cue.kind != .splitView else { return }
        let center = y + half
        guard let nearest = targets.min(by: { abs($0.center - center) < abs($1.center - center) }) else { return }
        var move: SidebarDropTarget.Target? = nearest.target
        var over: UInt64?
        if case let .row(other) = nearest.target {
            let passed = (nearest.center - frame.midY).sign == (center - nearest.center).sign
            if other == id {
                move = nil
            } else if abs(center - nearest.center) <= SidebarLayout.mergeZone, takesIntoFolder(id, on: other) {
                move = nil
                over = other
            } else if partnerOfTab[id] != other && !passed {
                move = nil
            }
        }
        rest(over: over, at: point)
        if let move, !movePending {
            movePending = true
            let target: SidebarDrop = switch move {
            case let .row(other): .row(id: other)
            case let .folder(folder): .folder(folder: folder)
            case .end: .end
            }
            rust.sidebar(.moveTab(id: id, target: target))
        }
    }

    /// Whether dropping tab `id` on `other`'s row can put the two in one folder: not pinned tabs,
    /// tabs already in the same folder or pair, or a window without folders.
    private func takesIntoFolder(_ id: UInt64, on other: UInt64) -> Bool {
        guard let space = spaceOfTab[id], !space.isEmpty, spaceOfTab[other] == space, partnerOfTab[id] != other,
              tabs[id]?.tab.pinned == false, tabs[other]?.tab.pinned == false || partnerOfTab[other] != nil
        else { return false }
        return folderOfTab[other] == nil || folderOfTab[other] != folderOfTab[id]
    }

    /// The dragged tab is over `other`'s row (nil for none) with the pointer at `point`; once it
    /// has rested there, dropping makes a folder.
    private func rest(over other: UInt64?, at point: CGPoint) {
        if other != nil, other == dwellTab {
            let resting = hypot(point.x - dwellRest.x, point.y - dwellRest.y) <= SidebarLayout.dwellSlop
            if resting || dwell == nil { return }
        }
        stopResting()
        guard let other else { return }
        dwellTab = other
        dwellRest = point
        let timer = Timer(timeInterval: SidebarLayout.folderDwell, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated {
                self?.dwell = nil
                self?.refreshCue()
            }
        }
        RunLoop.main.add(timer, forMode: .common)
        dwell = timer
    }

    private func stopResting() {
        dwell?.invalidate()
        dwell = nil
        guard dwellTab != nil else { return }
        dwellTab = nil
        refreshCue()
    }

    /// Shows what dropping at the last drag point would do, where the rows are now.
    private func refreshCue() {
        guard let id = drag.id, !dropped else {
            setCue(nil, .none)
            return
        }
        let nearest = splitTarget(for: id)
        if let nearest, let row = frames[.tab(nearest)], dragPoint.x >= dragWidth - SidebarLayout.splitZone,
           dragPoint.y >= row.minY, dragPoint.y < row.maxY {
            dwell?.invalidate()
            dwell = nil
            dwellTab = nil
            setCue(nearest, .splitView)
        } else if let dwellTab, dwell == nil {
            setCue(dwellTab, folderOfTab[dwellTab] == nil ? .newFolder : .intoFolder)
        } else {
            setCue(nearest, .none)
        }
    }

    /// The row whose Split View button shows: the one under the pointer or nearest to it, unless
    /// that is a pair, which has no room for a third tab.
    private func splitTarget(for id: UInt64) -> UInt64? {
        guard !compact else { return nil }
        let distance = { (frame: CGRect) in max(frame.minY - self.dragPoint.y, self.dragPoint.y - frame.maxY, 0) }
        let rows = dropTargets(for: id).compactMap { target -> (id: UInt64, distance: CGFloat)? in
            guard case let .row(other) = target.target, other != id, let frame = frames[.tab(other)] else { return nil }
            return (other, distance(frame))
        }
        guard let nearest = rows.min(by: { $0.distance < $1.distance })?.id, partnerOfTab[nearest] == nil else { return nil }
        return nearest
    }

    /// Shows the cue on `tab`'s row; on a pair's, around both rows.
    private func setCue(_ tab: UInt64?, _ kind: SidebarDropCue.Kind) {
        if cueTab != tab {
            if let cueTab { states[.tab(cueTab)]?.dropTarget = false }
            cueTab = tab
            if let tab { state(.tab(tab)).dropTarget = true }
        }
        let row = tab.flatMap { frames[.tab($0)] } ?? .zero
        let indent = tab.flatMap { tabs[$0]?.tab.indent }.map { CGFloat($0) } ?? 0
        var frame = row
        if let tab, let partner = partnerOfTab[tab], let other = frames[.tab(partner)] { frame = frame.union(other) }
        let button = tab.map { !compact && partnerOfTab[$0] == nil } ?? false
        if cue.kind != kind { cue.kind = kind }
        if cue.frame != frame { cue.frame = frame }
        if cue.button != button { cue.button = button }
        if cue.row != row { cue.row = row }
        if cue.indent != indent { cue.indent = indent }
        if cue.rowWidth != dragWidth { cue.rowWidth = dragWidth }
        if !button && kind == .none && cue.inset != 0 { cue.inset = 0 }
    }

    /// The pointer left the list during the drag, at `point` in the window.
    func dragOutside(at point: CGPoint) {
        guard !dropped, let id = drag.id else { return }
        stopResting()
        setCue(nil, .none)
        rust.sidebar(.dragTabOutside(id: id, x: point.x, y: point.y))
    }

    /// Ends the drag; the copy settles into the tab's row, or into its place in a folder once the
    /// list with it comes.
    func endDrag(outside: Bool, at point: CGPoint) {
        guard !dropped, let id = drag.id else { return }
        let onto: TabDrop = switch (outside, cue.kind, cueTab) {
        case (true, _, _): .outside(x: point.x, y: point.y)
        case let (_, .splitView, tab?): .splitView(tab: tab)
        case let (_, .newFolder, tab?), let (_, .intoFolder, tab?): .folder(tab: tab)
        default: .inPlace
        }
        dropped = true
        stopResting()
        setCue(nil, .none)
        if case .folder = onto {
            settling = true
            DispatchQueue.main.asyncAfter(deadline: .now() + SidebarLayout.settleLimit) { [weak self] in
                guard let self, self.settling, self.drag.id == id else { return }
                self.clearDrag()
            }
            rust.sidebar(.dropTab(id: id, onto: onto))
            return
        }
        rust.sidebar(.dropTab(id: id, onto: onto))
        guard !reduceMotion, let frame = frames[.tab(id)] else {
            clearDrag()
            return
        }
        withAnimation(.easeInOut(duration: Motion.short)) {
            drag.top = frame.minY
        } completion: { [weak self] in
            if self?.drag.id == id { self?.clearDrag() }
        }
    }

    private static func puts(_ row: SidebarRow, _ id: UInt64, inFolderOtherThan old: String?) -> Bool {
        if case let .tab(tab, _, _, folder) = row { tab == id && !folder.isEmpty && folder != old } else { false }
    }

    /// Takes the list in which tab `id` is in its new folder. The rows and the dragged copy move
    /// there from where they are; with Reduce Motion the ones that moved fade in instead.
    private func settle(_ id: UInt64, in snapshot: SidebarSnapshot, _ animation: Animation?) {
        settling = false
        let before = frames
        guard animation != nil else {
            applyFull(snapshot)
            clearDrag()
            let folder = folderOfTab[id]
            let moved = frames.keys.filter { key in
                switch key {
                case let .tab(tab): folderOfTab[tab] == folder && before[key]?.minY != frames[key]?.minY
                case let .folder(_, id): id == folder && before[key] == nil
                default: false
                }
            }
            moved.forEach { state($0).faded = true }
            DispatchQueue.main.async { [self] in
                withAnimation(.easeInOut(duration: Motion.standard)) {
                    moved.forEach { states[$0]?.faded = false }
                }
            }
            return
        }
        withAnimation(.easeInOut(duration: Motion.standard)) {
            applyFull(snapshot)
            if let frame = frames[.tab(id)] { drag.top = frame.minY }
        } completion: { [weak self] in
            if self?.drag.id == id { self?.clearDrag() }
        }
    }

    /// Esc: ends the drag with every tab back where it was.
    func revertDrag() {
        guard !dropped, let id = drag.id else { return }
        dropped = true
        animatesUntil = ProcessInfo.processInfo.systemUptime + SidebarLayout.clickAnimationWindow
        clearDrag()
        rust.sidebar(.revertTabDrag(id: id))
    }

    /// Ends any drag without a drop, as when the list leaves its window.
    func cancelDrags() {
        clearDrag()
        cancelHeaderDrag()
    }

    /// Clears the drag; one that was not dropped is ended in Rust too.
    private func clearDrag() {
        if let id = drag.id {
            states[.tab(id)]?.dragged = false
            if !dropped { rust.sidebar(.cancelTabDrag(id: id)) }
        }
        dropped = false
        settling = false
        drag.id = nil
        stopResting()
        setCue(nil, .none)
    }

    /// Turns the folder's name into a field, ending any other name's editing.
    func beginEdit(space: String, folder: String) {
        guard !compact, editing?.key != .folder(space, folder) else { return }
        endEdit(commit: true)
        for case let .row(.folder(rowSpace, id, name, _, _)) in items where rowSpace == space && id == folder {
            editing = SidebarFolderEdit(space: space, folder: folder, original: name, text: name)
            onEditing()
        }
    }

    func type(_ text: String) {
        if editing != nil, editing?.text != text { editing?.text = text }
    }

    func focus(_ field: NSTextField) {
        nameField = field
        // Once it is in the window.
        DispatchQueue.main.async { [weak self, weak field] in
            guard let field, self?.nameField === field, self?.editing != nil else { return }
            field.window?.makeFirstResponder(field)
        }
    }

    /// Whether `event` is on the name's field.
    func onNameField(_ event: NSEvent) -> Bool {
        guard let nameField, event.window === nameField.window else { return false }
        return nameField.bounds.contains(nameField.convert(event.locationInWindow, from: nil))
    }

    /// Ends editing a name: renames the folder, or leaves its name when not `commit` or blank.
    func endEdit(commit: Bool) {
        guard let edit = editing else { return }
        // Text still being composed counts as typed.
        let text = (nameField?.currentEditor()?.string ?? edit.text).trimmingCharacters(in: .whitespacesAndNewlines)
        editing = nil
        nameField = nil
        onEditing()
        if commit, !text.isEmpty, text != edit.original {
            rust.sidebar(.renameFolder(space: edit.space, folder: edit.folder, name: text))
        }
    }

    /// Rows of the dragged tab's space with its pinned state; unless pinned, that space's folder
    /// headers and its end (its New Tab row, else a row below the lowest target).
    private func dropTargets(for id: UInt64) -> [SidebarDropTarget] {
        guard let pinned = tabs[id]?.tab.pinned, let space = spaceOfTab[id] else { return [] }
        var targets: [SidebarDropTarget] = []
        var newTab: CGFloat?
        for item in items {
            switch item {
            case let .pair(left, right):
                for tab in [left, right] where spaceOfTab[tab] == space && tabs[tab]?.tab.pinned == pinned {
                    if let frame = frames[.tab(tab)] { targets.append(.init(center: frame.midY, target: .row(tab))) }
                }
            case let .row(.tab(tab, _, _, _)):
                if spaceOfTab[tab] == space, tabs[tab]?.tab.pinned == pinned, let frame = frames[.tab(tab)] {
                    targets.append(.init(center: frame.midY, target: .row(tab)))
                }
            case let .row(.folder(folderSpace, folder, _, _, _)):
                if !pinned, folderSpace == space, let frame = frames[item.id] {
                    targets.append(.init(center: frame.midY, target: .folder(folder)))
                }
            case let .row(.newTab(rowSpace, _, _)):
                if rowSpace == space { newTab = frames[item.id]?.midY }
            default: break
            }
        }
        if !pinned, let last = targets.map(\.center).max() {
            targets.append(.init(center: newTab ?? last + SidebarLayout.tabRowHeight, target: .end))
        }
        return targets
    }

    var draggingHeader: Bool { header.space != nil }

    /// A row's frame, as wide as the list.
    func frame(of key: SidebarKey) -> CGRect? {
        frames[key].map { CGRect(x: 0, y: $0.minY, width: 1, height: $0.height) }
    }

    private func spacesOfProfile(of space: String) -> [String] {
        guard let profile = profileOfSpace[space] else { return [] }
        return spaceOrder.filter { profileOfSpace[$0] == profile }
    }

    /// Whether a press on `space`'s header can become a drag: in the all-spaces view, among two
    /// or more spaces of its profile.
    func canDragHeader(_ space: String) -> Bool {
        let collapsible = items.contains { item in
            if case let .row(.space(id, _, _, collapsible, _, _, _, _, _, _, _)) = item { id == space && collapsible } else { false }
        }
        return collapsible && spacesOfProfile(of: space).count >= 2
    }

    func beginHeaderDrag(_ space: String, pressedAt point: CGPoint) {
        guard let frame = frames[.space(space)] else { return }
        let order = spacesOfProfile(of: space)
        guard let from = order.firstIndex(of: space) else { return }
        hover(at: nil)
        headerOrder = order
        headerFrom = from
        headerTo = from
        headerGrab = point.y - frame.minY
        header.top = frame.minY
        header.marker = nil
        header.cancelling = false
        header.space = space
        pressStartedHeaderDrag = true
        state(.space(space)).dragged = true
    }

    /// Moves the header's copy with the pointer at `point` and marks the border between spaces it
    /// would go to; `cancelling` when releasing there would put it back.
    func continueHeaderDrag(at point: CGPoint, cancelling: Bool) {
        guard let space = header.space, let frame = frames[.space(space)] else { return }
        let borders = headerBorders()
        guard let top = borders.min(), let bottom = borders.max() else { return }
        let half = frame.height / 2
        let y = min(max(point.y - headerGrab, top - half), bottom - half)
        header.top = y
        header.cancelling = cancelling
        let center = y + half
        guard let (border, borderY) = borders.enumerated().min(by: { abs($0.1 - center) < abs($1.1 - center) }) else { return }
        headerTo = border > headerFrom ? border - 1 : border
        header.marker = headerTo == headerFrom || cancelling ? nil : borderY
    }

    /// Ends the drag: the space moves once, unless releasing cancels.
    func endHeaderDrag(cancelling: Bool) {
        guard let space = header.space else { return }
        if !cancelling && headerTo != headerFrom {
            rust.sidebar(.moveSpace(space: space, position: UInt32(headerTo), order: headerOrder))
        }
        cancelHeaderDrag()
    }

    func cancelHeaderDrag() {
        if let space = header.space { states[.space(space)]?.dragged = false }
        header.space = nil
        header.marker = nil
    }

    /// The borders between the dragged header's profile's spaces, from above the first to below
    /// the last: the top of the first header, the middle of the gap above each other one, and the
    /// bottom of the list.
    private func headerBorders() -> [CGFloat] {
        var borders: [CGFloat] = []
        for (index, space) in headerOrder.enumerated() {
            guard let frame = frames[.space(space)] else { continue }
            let gap = items.first { $0.id == .space(space) }?.gap ?? 0
            borders.append(index == 0 ? frame.minY : frame.minY - gap / 2)
        }
        borders.append(height)
        return borders
    }

    /// Whether `point` (in the list, the list `width` wide) is on a tab row's trailing buttons,
    /// where a press is not a drag.
    func onButtons(_ id: UInt64, at point: CGPoint, width: CGFloat) -> Bool {
        guard !compact, let tab = tabs[id]?.tab else { return false }
        let buttons = tab.muted || tab.playing ? 2 : 1
        let zone = SidebarLayout.closeTrailing + CGFloat(buttons) * Sizing.iconButton
            + CGFloat(buttons - 1) * SidebarLayout.audioGap
        return point.x >= width - zone
    }

    /// Marks the row at `point` (in the list, or nil when the pointer is not over it) as hovered.
    func hover(at point: CGPoint?) {
        let key = dragging ? nil : point.flatMap(row(at:))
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
        if case let .row(.space(_, _, _, _, _, _, _, _, _, gap, _)) = self { gap } else { SidebarLayout.rowGap }
    }
}

/// The sidebar's list of spaces, folders, site groups and tabs, drawn inside the scroll view Rust
/// owns.
struct SidebarList: View {
    let model: SidebarModel

    var body: some View {
        SidebarRows(model: model)
            .modifier(RowsUnderCopy(model: model, cue: model.cue, drag: model.drag))
            .overlay(alignment: .topLeading) { DraggedTabRow(model: model, drag: model.drag) }
            .overlay(alignment: .topLeading) { DropCue(model: model, cue: model.cue, drag: model.drag) }
            .overlay(alignment: .topLeading) { DraggedSpaceHeader(model: model, drag: model.header) }
            .modifier(SlideOffset(slide: model.slide))
            .overlay(alignment: .topLeading) { SlidePanes(slide: model.slide) }
            // The hosting view takes the list's new height at once, ahead of the rows' motion, and
            // would center a list of another height in it. `minHeight` lets this frame be shorter
            // than the rows.
            .frame(minHeight: 0, maxHeight: .infinity, alignment: .top)
            .accessibilityPreview(debugAccessibility)
    }
}

private struct SidebarRows: View {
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
    }
}

/// Moves the list with a slide; only this reads the offset, so the rows are not rebuilt.
private struct SlideOffset: ViewModifier {
    let slide: SidebarSlide

    func body(content: Content) -> some View {
        content.offset(x: slide.x).opacity(slide.opacity)
    }
}

private struct SlidePanes: View {
    let slide: SidebarSlide

    var body: some View {
        ZStack(alignment: .topLeading) {
            ForEach(slide.panes) { pane in
                SlidePaneView(pane: pane)
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

private struct SlidePaneView: View {
    let pane: SidebarSlidePane

    var body: some View {
        SidebarRows(model: pane.model).offset(x: pane.x, y: pane.y).opacity(pane.opacity)
    }
}

/// Cuts the list out where the dragged copy is, so that two titles are never drawn over each
/// other, not even while rows pass under it. A clip rather than a mask: a mask composites the
/// rows on their own, and their ink no longer blends with the window's glass.
private struct RowsUnderCopy: ViewModifier {
    let model: SidebarModel
    let cue: SidebarDropCue
    let drag: SidebarDragState

    func body(content: Content) -> some View {
        let shows = drag.id != nil && cue.kind == .none && !model.compact
        let clip = RowsClip(
            top: shows ? drag.top : nil, height: SidebarLayout.tabRowHeight, radius: Radius.row,
            overflow: SidebarLayout.clipOverflow
        )
        content.clipShape(clip, style: FillStyle(eoFill: true))
    }
}

/// The list, without the row at `top`.
nonisolated private struct RowsClip: Shape {
    var top: CGFloat?
    let height: CGFloat
    let radius: CGFloat
    /// How far past the list's ends the rows are still drawn.
    let overflow: CGFloat

    var animatableData: CGFloat {
        get { top ?? 0 }
        set { if top != nil { top = newValue } }
    }

    func path(in rect: CGRect) -> Path {
        // Rows leaving a list that got shorter are drawn past its end until they are gone.
        var path = Path(rect.insetBy(dx: 0, dy: -overflow))
        if let top {
            path.addRoundedRect(
                in: CGRect(x: rect.minX, y: top, width: rect.width, height: height),
                cornerSize: CGSize(width: radius, height: radius), style: .continuous
            )
        }
        return path
    }
}

/// The copy of the dragged tab's row that follows the pointer.
private struct DraggedTabRow: View {
    let model: SidebarModel
    let drag: SidebarDragState
    @State private var state = SidebarRowState()

    var body: some View {
        if let id = drag.id, let tab = model.tabs[id] {
            // Over a target, the cue shows what is dragged, so the two titles never overlap.
            TabRow(model: model, tab: tab, state: state, copy: true)
                .background {
                    if !model.compact {
                        RoundedRectangle.rounded(Radius.row)
                            .fill(Fill.hover)
                            .strokeBorder(Fill.border, lineWidth: 1)
                    }
                }
                .opacity(model.cue.kind == .none ? 1 : model.compact ? SidebarLayout.copyOpacityOnTarget : 0)
                .offset(y: drag.top)
                .allowsHitTesting(false)
                .accessibilityHidden(true)
        }
    }
}

/// The copy of the dragged space header that follows the pointer, and the line marking where the
/// space would go.
private struct DraggedSpaceHeader: View {
    let model: SidebarModel
    let drag: SidebarHeaderDragState

    var body: some View {
        if let space = drag.space,
           case let .row(.space(_, name, initial, collapsible, collapsed, current, dot, mark, _, _, _))? =
               model.items.first(where: { $0.id == .space(space) }) {
            ZStack(alignment: .topLeading) {
                SpaceHeaderRow(
                    model: model, space: space, name: name, initial: initial, collapsible: collapsible,
                    collapsed: collapsed, current: current, dot: dot, mark: mark, copy: true
                )
                .opacity(drag.cancelling ? SidebarLayout.cancellingOpacity : 1)
                .offset(y: drag.top)
                if let marker = drag.marker {
                    Capsule()
                        .fill(ColorRole.text)
                        .frame(height: SidebarLayout.markerHeight)
                        .offset(y: marker - SidebarLayout.markerHeight / 2)
                }
            }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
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
            VStack(alignment: .leading, spacing: SidebarLayout.rowGap) {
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
            case let .space(space, name, initial, collapsible, collapsed, current, dot, mark, _, _, _):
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
            case let .tab(id, _, _, _):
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
        background { RowFill(hovered: hovered, selected: selected) }
    }
}

private struct RowFill: View {
    let hovered: Bool
    let selected: Bool
    @Environment(\.selectedFillHasEdge) private var hasEdge

    var body: some View {
        let shape = RoundedRectangle.rounded(Radius.row)
        ZStack {
            if selected { shape.fill(Fill.selected).selectedEdge(in: shape) }
            if hovered, !(selected && hasEdge) { shape.fill(Fill.hover) }
        }
    }
}

/// A press that acts once when the button goes down; ⌃-click is left for the menu.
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

private extension View {
    func onPress(_ action: @escaping () -> Void) -> some View {
        modifier(PressModifier(action: action))
    }
}

private struct TabRow: View {
    let model: SidebarModel
    let tab: SidebarTabModel
    let state: SidebarRowState
    /// The copy that follows the pointer in a drag, without buttons.
    var copy = false

    var body: some View {
        let content = tab.tab
        let compact = model.compact
        let hovered = state.hovered
        let buttons = !copy && !state.dropTarget
        let busy = !hovered && content.busy && buttons
        let showsClose = (hovered || (content.pinned && !busy)) && buttons
        let showsAudio = (content.muted || content.playing) && buttons
        // The dragged copy runs under the Split View button too.
        let cued = copy ? model.cue.button : state.dropTarget
        let inset: CGFloat = cued ? model.cue.inset
            : showsAudio ? SidebarLayout.clearInsetWithAudio
            : (showsClose || busy) ? SidebarLayout.clearInset : 0
        // A drop's word may take the title's whole room.
        let covered = state.dropTarget
            && model.cue.rowWidth - content.indent - Sizing.icon - SidebarLayout.titleGap - inset
            < SidebarLayout.dropTitleMinWidth
        ZStack(alignment: .leading) {
            Color.clear
                .contentShape(Rectangle())
                .onPress { model.rust.sidebar(.selectTab(id: content.id)) }
            HStack(spacing: SidebarLayout.titleGap) {
                TabFavicon(model: model, content: content)
                if !compact {
                    FadingText(content.label, clearInset: inset)
                        .opacity(covered ? 0 : 1)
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
                        .materialInk()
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
                            .materialInk()
                        }
                    }
                    .frame(width: Sizing.iconButton)
                }
                .padding(.trailing, SidebarLayout.closeTrailing)
            } else if busy {
                // Centered on the favicon's trailing edge.
                BlinkingDot(color: Color(nsColor: .systemYellow))
                    .frame(width: Sizing.icon)
                    .padding(.leading, SidebarLayout.iconLeading + Sizing.icon / 2)
                    .allowsHitTesting(false)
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
        .frame(maxWidth: .infinity, alignment: .leading)
        .rowFill(hovered: hovered, selected: content.active)
        .clipShape(RoundedRectangle.rounded(Radius.row))
        .opacity(state.dragged || state.faded ? 0 : 1)
        .help(content.label)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(content.label)
        .accessibilityAddTraits(content.active ? [.isButton, .isSelected] : .isButton)
        .accessibilityAction { model.rust.sidebar(.selectTab(id: content.id)) }
        .accessibilityAction(.showMenu) { model.showMenu(of: .tab(content.id)) }
        .accessibilityAction(named: content.pinned ? SidebarText.unpinTab : SidebarText.closeTab) {
            model.rust.sidebar(content.pinned ? .unpinTab(id: content.id) : .closeTab(id: content.id))
        }
        .accessibilityActions {
            if content.muted || content.playing {
                Button(content.muted ? SidebarText.unmute : SidebarText.mute) {
                    model.rust.sidebar(.toggleMute(id: content.id))
                }
            }
        }
    }
}

private struct TabFavicon: View {
    let model: SidebarModel
    let content: SidebarTab

    var body: some View {
        Group {
            if let image = model.icon(content.icon) {
                image.resizable().scaledToFit()
            } else {
                Image(systemName: "globe")
                    .foregroundStyle(ColorRole.secondaryTextOnGlass)
                    .materialInk()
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
            // Without a minimum, the frame would be as wide as the whole title and widen the row.
            .frame(minWidth: 0, maxWidth: .infinity, alignment: .leading)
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
            .materialInk()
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
                .strokeBorder(ColorRole.secondaryTextOnGlass, lineWidth: SidebarLayout.unreadRingWidth)
                .frame(width: SidebarLayout.dotSize, height: SidebarLayout.dotSize)
                .materialInk()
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
            .onChange(of: reduceMotion, initial: true) { _, still in
                blink(&dim, !still)
            }
    }
}

/// Starts or stops a busy dot's blink. Stopping sets `dim` with an animation of its own, which
/// replaces the repeating one; without an animation it would keep running.
func blink(_ dim: inout Bool, _ on: Bool) {
    if on {
        withAnimation(.easeInOut(duration: SidebarLayout.blinkDuration).repeatForever(autoreverses: true)) {
            dim = true
        }
    } else {
        withAnimation(.linear(duration: 0)) {
            dim = false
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
    /// The copy that follows the pointer in a drag, which is never hovered or dimmed.
    var copy = false

    var body: some View {
        let state = copy ? SidebarRowState() : model.state(.space(space))
        let compact = model.compact
        // The current space's name stands out among the names of all spaces.
        let emphasized = collapsible && current
        let color = emphasized ? ColorRole.text : ColorRole.secondaryTextOnGlass
        let help = collapsed ? L10n.spacesExpand(name: name) : L10n.spacesCollapse(name: name)
        Group {
            if compact {
                Text(initial)
                    .textRole(.body, weight: .semibold)
                    .foregroundStyle(color)
                    .materialInk()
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
                        .materialInk()
                        .lineLimit(1)
                        .truncationMode(.tail)
                    if collapsible {
                        Chevron(collapsed: collapsed, size: SidebarLayout.chevronSize, weight: .semibold, color: color)
                            .materialInk()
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
        .opacity(state.dragged ? SidebarLayout.draggedHeaderOpacity : 1)
        .gesture(
            DragGesture(minimumDistance: 0).onEnded { value in
                let moved = hypot(value.translation.width, value.translation.height)
                guard collapsible, moved <= SidebarLayout.clickSlop, state.hovered, !model.pressStartedHeaderDrag else { return }
                model.toggle(.toggleSpace(space: space))
            }
        )
        .help(collapsible ? help : name)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(L10n.spacesHeaderAccessibility(name: name))
        .accessibilityHint(collapsible ? help : "")
        .accessibilityAddTraits(current ? .isSelected : [])
        .accessibilityHeader(press: collapsible ? { model.toggle(.toggleSpace(space: space)) } : nil)
        .accessibilityAction(.showMenu) { model.showMenu(of: .space(space)) }
    }
}

private extension View {
    /// A button that does `press`, or only a heading without one.
    @ViewBuilder
    func accessibilityHeader(press: (() -> Void)?) -> some View {
        if let press {
            accessibilityAddTraits(.isButton).accessibilityAction(.default, press)
        } else {
            accessibilityAddTraits(.isHeader)
        }
    }
}

private struct FolderHeaderRow: View {
    let model: SidebarModel
    let space: String
    let folder: String
    let name: String
    let collapsed: Bool

    var body: some View {
        if model.editing?.key == .folder(space, folder) {
            HStack(spacing: SidebarLayout.titleGap) {
                icon
                FolderNameField(model: model)
            }
            .padding(.leading, SidebarLayout.iconLeading)
            .padding(.trailing, SidebarLayout.closeTrailing)
            .frame(height: SidebarLayout.headerHeight)
            .frame(maxWidth: .infinity, alignment: .leading)
            .opacity(model.state(.folder(space, folder)).faded ? 0 : 1)
        } else {
            header
        }
    }

    private var icon: some View {
        Image(systemName: "folder")
            .foregroundStyle(ColorRole.secondaryTextOnGlass)
            .materialInk()
            .frame(width: Sizing.icon)
            .accessibilityLabel(SidebarText.folder)
    }

    private var header: some View {
        HeaderRowLayout(model: model, key: .folder(space, folder), collapsed: collapsed) {
            icon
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

/// The field a folder's name is edited in, over its header.
private struct FolderNameField: View {
    let model: SidebarModel

    var body: some View {
        TextInput(
            text: Binding(get: { model.editing?.text ?? "" }, set: { model.type($0) }),
            label: SidebarText.renameFolder,
            role: .listRow,
            onCommand: { selector in
                switch selector {
                case #selector(NSResponder.insertNewline(_:)), #selector(NSResponder.insertTab(_:)),
                    #selector(NSResponder.insertBacktab(_:)):
                    model.endEdit(commit: true)
                case #selector(NSResponder.cancelOperation(_:)):
                    model.endEdit(commit: false)
                default:
                    return false
                }
                return true
            },
            onFocusChange: { focused in
                if !focused { model.endEdit(commit: true) }
            },
            onMake: { model.focus($0) }
        )
        .padding(.horizontal, Spacing.small)
        .frame(height: SidebarLayout.nameFieldHeight)
        .background {
            RoundedRectangle.rounded(Radius.button)
                .fill(ColorRole.page)
                .strokeBorder(Fill.border, lineWidth: 1)
        }
    }
}

/// What dropping the dragged tab would do, drawn over the list and the dragged copy: an outline
/// around the row and, at its trailing edge, the dragged tab's favicon, a word for the drop (a
/// symbol where no word fits) and the Split View button.
private struct DropCue: View {
    let model: SidebarModel
    let cue: SidebarDropCue
    let drag: SidebarDragState

    var body: some View {
        if cue.button || cue.kind != .none {
            ZStack(alignment: .topLeading) {
                if cue.kind != .none {
                    RoundedRectangle.rounded(Radius.row)
                        .strokeBorder(ColorRole.secondaryText, lineWidth: SidebarLayout.dropBorderWidth)
                        .frame(height: cue.frame.height)
                        .offset(y: cue.frame.minY)
                }
                if !model.compact {
                    content.offset(y: cue.row.minY)
                }
            }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
    }

    private var content: some View {
        let start = cue.indent + Sizing.icon
        // The room before the word: up to the end of the title's room, or of the row's favicon.
        let beside = start + SidebarLayout.titleGap + SidebarLayout.dropTitleMinWidth + Spacing.small
        let over = start + Spacing.small
        return Group {
            if let label, let id = drag.id, let dragged = model.tabs[id]?.tab {
                // What a drop does matters more than the title under it or what is dragged.
                ViewThatFits(in: .horizontal) {
                    end(after: beside) {
                        TabFavicon(model: model, content: dragged)
                        word(label)
                    }
                    end(after: beside) { word(label) }
                    end(after: over) { word(label) }
                    end(after: beside) { mark(of: dragged) }
                    end(after: over) { mark(of: dragged) }
                }
            } else {
                end(after: beside) { EmptyView() }
            }
        }
        // In a row too narrow for what is before it, the button stays at the trailing edge.
        .frame(minWidth: 0, maxWidth: .infinity, alignment: .trailing)
        .frame(height: SidebarLayout.tabRowHeight)
    }

    /// The row's trailing end, `leading` or more from its start.
    private func end(after leading: CGFloat, @ViewBuilder _ mark: () -> some View) -> some View {
        let trailing = cue.button ? SidebarLayout.closeTrailing : Spacing.standard
        return HStack(spacing: Spacing.small) {
            mark()
            if cue.button {
                // Drawn as the row's own buttons are; the drop is what acts.
                IconButton(SidebarText.splitView, symbol: "rectangle.split.2x1", isOn: cue.kind == .splitView) {}
                    .materialInk()
            }
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width in
            cue.inset = width + trailing + Spacing.small
        }
        .padding(.leading, leading)
        .padding(.trailing, trailing)
    }

    /// What stands for the drop where its word does not fit. The Split View button says it by
    /// itself, so beside it the dragged tab's favicon stays.
    @ViewBuilder private func mark(of dragged: SidebarTab) -> some View {
        switch cue.kind {
        case .newFolder: symbol("folder.badge.plus")
        case .intoFolder: symbol("folder")
        case .none, .splitView: TabFavicon(model: model, content: dragged)
        }
    }

    private func symbol(_ name: String) -> some View {
        Image(systemName: name)
            .foregroundStyle(ColorRole.secondaryTextOnGlass)
            .materialInk()
            .frame(height: Sizing.icon)
    }

    private func word(_ label: String) -> some View {
        Text(label)
            .textRole(.caption)
            .foregroundStyle(ColorRole.secondaryTextOnGlass)
            .materialInk()
            .lineLimit(1)
            .fixedSize()
    }

    private var label: String? {
        switch cue.kind {
        case .none: nil
        case .splitView: SidebarText.splitView
        case .newFolder: SidebarText.createFolder
        case .intoFolder: SidebarText.moveIntoFolder
        }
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
                    Image(systemName: "globe").foregroundStyle(ColorRole.secondaryTextOnGlass).materialInk()
                }
            }
            .frame(width: Sizing.icon, height: Sizing.icon)
        } title: {
            Text(name)
        } detail: {
            Text(String(count))
                .textRole(.body)
                .foregroundStyle(ColorRole.tertiaryText)
                .materialInk()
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
                        .foregroundStyle(ColorRole.secondaryTextOnGlass)
                        .materialInk()
                        .lineLimit(1)
                        .truncationMode(.tail)
                    detail
                    Chevron(collapsed: collapsed, size: nil, weight: .regular, color: ColorRole.tertiaryText)
                        .materialInk()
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
        .opacity(state.faded ? 0 : 1)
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
        let color = state.hovered ? ColorRole.text : ColorRole.secondaryTextOnGlass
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
            .materialInk()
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
    /// The height kept while the list scrolls up ahead of getting shorter.
    private var heldHeight: CGFloat?
    private var resizes = 0
    /// The row a press went down on, if a drag can start there (a tab away from its buttons, or a
    /// space header that can be dragged), until the button goes up.
    private var press: (key: SidebarKey, point: CGPoint, previous: UInt64?)?
    private var escapeMonitor: Any?
    private var draggedOutside = false
    /// The last drag event, replayed while the pointer rests past the list's edge.
    private var lastDrag: NSEvent?
    private var edgeScroll: Timer?
    private var windowObservers: [NSObjectProtocol] = []
    private var pressMonitor: Any?
    private weak var focusBeforeEditing: NSView?

    init(viewID: UInt64, model: SidebarModel) {
        self.viewID = viewID
        self.model = model
        super.init(rootView: SidebarList(model: model))
        // The height comes from the rows' known heights, so a row's change does not measure the list.
        sizingOptions = []
        model.onEditing = { [weak self] in self?.editingChanged() }
        model.slide.viewport = { [weak self] in
            guard let self, let scroll = self.enclosingScrollView else { return (0, 0, 0) }
            let clip = scroll.contentView.bounds
            let document = scroll.documentView?.frame.height ?? self.frame.height
            return (clip.minY, clip.height, document - self.frame.height)
        }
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
        NSSize(width: NSView.noIntrinsicMetric, height: heldHeight ?? model.height)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { nil }

    isolated deinit {
        stopWatchingEscape()
        if let pressMonitor { NSEvent.removeMonitor(pressMonitor) }
        observers.forEach(NotificationCenter.default.removeObserver)
        windowObservers.forEach(NotificationCenter.default.removeObserver)
        noctis_ui_view_closed(viewID)
    }

    func receive(_ json: UnsafePointer<UInt8>?, _ len: Int) {
        guard let update = decode(SidebarUpdate.self, json, len) else { return }
        let height = model.height
        if case .editFolderName = update {
            // A new folder's header drawn for the first time while the edit begins would miss it.
            superview?.layoutSubtreeIfNeeded()
        }
        model.apply(update)
        if model.height != height { resize() }
        if case let .revealSpace(space) = update, let frame = model.frame(of: .space(space)) {
            superview?.layoutSubtreeIfNeeded()
            scrollToVisible(isFlipped ? frame : CGRect(x: frame.minX, y: bounds.height - frame.maxY, width: frame.width, height: frame.height))
        }
        if case let .editFolderName(space, folder) = update { revealFolder(space: space, folder: folder) }
        // Rows that moved under the still pointer count as hovered once laid out.
        DispatchQueue.main.async { [weak self] in self?.refreshHover() }
    }

    /// Takes the list's new height. Where a shorter list would pull the scroll position up, scrolls
    /// there along with the rows first, so the rows above do not jump.
    private func resize() {
        resizes += 1
        let held = heldHeight != nil
        heldHeight = nil
        guard let scroll = enclosingScrollView, let document = scroll.documentView else {
            invalidateIntrinsicContentSize()
            return
        }
        let clip = scroll.contentView
        if held {
            // Stops the scroll under way where it is.
            NSAnimationContext.runAnimationGroup { context in
                context.duration = 0
                clip.animator().setBoundsOrigin(clip.bounds.origin)
            }
        }
        let shortened = document.frame.height - (frame.height - model.height)
        let end = max(shortened - clip.bounds.height, 0)
        guard let motion = model.motion, model.height < frame.height, clip.bounds.minY > end else {
            invalidateIntrinsicContentSize()
            return
        }
        heldHeight = frame.height
        let resize = resizes
        NSAnimationContext.runAnimationGroup { context in
            context.duration = motion
            context.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
            clip.animator().setBoundsOrigin(NSPoint(x: clip.bounds.minX, y: end))
        } completionHandler: { [weak self] in
            MainActor.assumeIsolated {
                guard let self, self.resizes == resize else { return }
                self.heldHeight = nil
                self.invalidateIntrinsicContentSize()
                scroll.reflectScrolledClipView(clip)
            }
        }
    }

    /// Scrolls the folder's header into view, with its first rows if they fit.
    private func revealFolder(space: String, folder: String) {
        guard var frame = model.frame(of: .folder(space, folder)) else { return }
        superview?.layoutSubtreeIfNeeded()
        let rows = SidebarLayout.revealedRows * (SidebarLayout.tabRowHeight + SidebarLayout.rowGap)
        let visible = enclosingScrollView?.contentView.bounds.height ?? 0
        frame.size.height = max(min(frame.height + rows, visible, model.height - frame.minY), frame.height)
        let rect = isFlipped ? frame : CGRect(x: frame.minX, y: bounds.height - frame.maxY, width: frame.width, height: frame.height)
        NSAnimationContext.runAnimationGroup { context in
            context.duration = model.reduceMotion ? 0 : Motion.standard
            context.allowsImplicitAnimation = !model.reduceMotion
            scrollToVisible(rect)
        }
    }

    /// While a folder's name is edited, a press anywhere else ends it and still does what it does.
    private func editingChanged() {
        if model.editing == nil {
            if let pressMonitor { NSEvent.removeMonitor(pressMonitor) }
            pressMonitor = nil
            let previous = focusBeforeEditing
            focusBeforeEditing = nil
            // Unless something else has taken the focus by then.
            DispatchQueue.main.async { [weak self] in
                guard let window = self?.window, let previous, window.firstResponder === window,
                      previous.window === window, !previous.isHiddenOrHasHiddenAncestor else { return }
                window.makeFirstResponder(previous)
            }
            return
        }
        // A field editor stands in for its field.
        let responder = window?.firstResponder
        focusBeforeEditing = ((responder as? NSTextView)?.delegate as? NSView) ?? responder as? NSView
        guard pressMonitor == nil else { return }
        pressMonitor = NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown, .otherMouseDown]) { [weak self] event in
            if let self, !self.model.onNameField(event) { self.model.endEdit(commit: true) }
            return event
        }
    }

    override func viewWillMove(toWindow newWindow: NSWindow?) {
        super.viewWillMove(toWindow: newWindow)
        guard newWindow !== window else { return }
        endPress()
        windowObservers.forEach(NotificationCenter.default.removeObserver)
        windowObservers = []
        guard let newWindow else { return }
        let center = NotificationCenter.default
        for name in [NSWindow.willCloseNotification, NSWindow.didMiniaturizeNotification] {
            windowObservers.append(center.addObserver(forName: name, object: newWindow, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.endPress() }
            })
        }
        windowObservers.append(center.addObserver(forName: NSApplication.didHideNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.endPress() }
        })
    }

    override func viewDidHide() {
        super.viewDidHide()
        endPress()
    }

    /// Ends a press or drag the window can no longer finish.
    private func endPress() {
        press = nil
        draggedOutside = false
        stopWatchingEscape()
        stopEdgeScroll()
        model.cancelDrags()
        model.endEdit(commit: true)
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
        model.pressStartedHeaderDrag = false
        // Before the press's selection reaches Rust and comes back.
        let previous = model.activeTab
        super.mouseDown(with: event)
        let point = listPoint(convert(event.locationInWindow, from: nil))
        switch model.row(at: point) {
        case let .tab(id) where !model.onButtons(id, at: point, width: bounds.width):
            press = (.tab(id), point, previous)
        case let .space(space) where model.canDragHeader(space):
            press = (.space(space), point, nil)
        case let .folder(space, folder) where event.clickCount == 2:
            press = nil
            // After the press itself, which undoes the first one's toggle.
            DispatchQueue.main.async { [weak self] in
                self?.model.beginEdit(space: space, folder: folder)
                self?.revealFolder(space: space, folder: folder)
            }
        default:
            press = nil
        }
    }

    override func mouseDragged(with event: NSEvent) {
        super.mouseDragged(with: event)
        guard let press else { return }
        if case let .space(space) = press.key {
            dragHeader(space, pressedAt: press.point, with: event)
            return
        }
        guard case let .tab(id) = press.key else { return }
        if !model.dragging {
            let point = listPoint(convert(event.locationInWindow, from: nil))
            guard abs(point.y - press.point.y) >= SidebarLayout.dragThreshold else { return }
            model.beginDrag(id, pressedAt: press.point, previous: press.previous)
            watchEscape()
        }
        followEdge(event)
        continueTabDrag(with: event)
    }

    private func continueTabDrag(with event: NSEvent) {
        let local = convert(event.locationInWindow, from: nil)
        if local.x < 0 || local.x > bounds.width {
            draggedOutside = true
            model.dragOutside(at: event.locationInWindow)
        } else {
            if draggedOutside {
                draggedOutside = false
                model.dragOutside(at: event.locationInWindow)
            }
            model.continueDrag(at: listPoint(local), width: bounds.width)
        }
    }

    override func mouseUp(with event: NSEvent) {
        super.mouseUp(with: event)
        press = nil
        draggedOutside = false
        stopEdgeScroll()
        if model.draggingHeader {
            model.endHeaderDrag(cancelling: farFromList(event))
            stopWatchingEscape()
            return
        }
        stopWatchingEscape()
        guard model.dragging else { return }
        let local = convert(event.locationInWindow, from: nil)
        model.endDrag(outside: local.x < 0 || local.x > bounds.width, at: event.locationInWindow)
    }

    private func dragHeader(_ space: String, pressedAt start: CGPoint, with event: NSEvent) {
        let point = listPoint(convert(event.locationInWindow, from: nil))
        if !model.draggingHeader {
            guard abs(point.y - start.y) >= SidebarLayout.dragThreshold else { return }
            model.beginHeaderDrag(space, pressedAt: start)
            watchEscape()
        }
        followEdge(event)
        continueHeaderDrag(with: event)
    }

    private func continueHeaderDrag(with event: NSEvent) {
        model.continueHeaderDrag(at: listPoint(convert(event.locationInWindow, from: nil)), cancelling: farFromList(event))
    }

    /// Scrolls toward the pointer past the top or bottom of the part of the list that shows, now
    /// and on a timer for as long as it rests there, so the drag goes on without moving.
    private func followEdge(_ event: NSEvent) {
        lastDrag = event
        scrollTowardPointer(event)
        guard edgeScroll == nil else { return }
        let timer = Timer(timeInterval: SidebarLayout.edgeScrollPeriod, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.scrollAtEdge() }
        }
        RunLoop.main.add(timer, forMode: .common)
        edgeScroll = timer
    }

    private func scrollAtEdge() {
        guard let event = lastDrag, model.dragging || model.draggingHeader else {
            stopEdgeScroll()
            return
        }
        guard scrollTowardPointer(event) else { return }
        if model.draggingHeader {
            continueHeaderDrag(with: event)
        } else {
            continueTabDrag(with: event)
        }
    }

    private func stopEdgeScroll() {
        edgeScroll?.invalidate()
        edgeScroll = nil
        lastDrag = nil
    }

    /// Scrolls by as far as `event` is past the top or bottom of the part of the list that shows;
    /// true if the list moved.
    @discardableResult
    private func scrollTowardPointer(_ event: NSEvent) -> Bool {
        let point = convert(event.locationInWindow, from: nil)
        let visible = visibleRect
        let past = point.y < visible.minY ? point.y - visible.minY : max(point.y - visible.maxY, 0)
        let y = min(max(visible.minY + past, 0), max(bounds.height - visible.height, 0))
        guard y != visible.minY else { return false }
        scroll(CGPoint(x: visible.minX, y: y))
        return true
    }

    /// Whether `event` is farther than the cancel distance outside the list's scroll view.
    private func farFromList(_ event: NSEvent) -> Bool {
        guard let scroll = enclosingScrollView else { return true }
        let point = scroll.convert(event.locationInWindow, from: nil)
        let bounds = scroll.bounds
        let dx = max(bounds.minX - point.x, point.x - bounds.maxX, 0)
        let dy = max(bounds.minY - point.y, point.y - bounds.maxY, 0)
        return hypot(dx, dy) > SidebarLayout.cancelDistance
    }

    /// Esc during a drag puts the space or the tab back.
    private func watchEscape() {
        guard escapeMonitor == nil else { return }
        escapeMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            guard event.keyCode == SidebarLayout.escapeKeyCode, let self, self.model.draggingHeader || self.model.dragging else { return event }
            self.model.revertDrag()
            self.model.cancelHeaderDrag()
            self.draggedOutside = false
            self.press = nil
            self.stopWatchingEscape()
            self.stopEdgeScroll()
            return nil
        }
    }

    private func stopWatchingEscape() {
        if let escapeMonitor { NSEvent.removeMonitor(escapeMonitor) }
        escapeMonitor = nil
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
