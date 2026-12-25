// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The row of space dots at the bottom of the sidebar. Rust decides what it shows, switches and
// moves spaces and opens the menus; Swift lays out the dots, scrolls them and follows drags.

import AppKit
import DesignSystem
import NoctisUIBridge
import SwiftUI

extension RustBridge {
    func spaceStrip(_ action: SpaceStripAction) {
        send(.spaceStrip(action: action))
    }
}

enum StripLayout {
    static let rowHeight: CGFloat = 30
    static let profileLineHeight: CGFloat = 16
    /// The sidebar's padding, where the row starts.
    static let leading: CGFloat = Spacing.standard
    /// From the sidebar's trailing edge to New Space's center, which lines it up with the headers'
    /// trailing buttons.
    static let addCenterInset: CGFloat = 24
    static let addGap: CGFloat = Spacing.small
    /// Narrowest width per dot at which all dots keep their full size, and the narrowest of all;
    /// below it the row scrolls.
    static let largeMinCell: CGFloat = 32
    static let smallMinCell: CGFloat = 17
    /// Extra room between the dots of two profiles.
    static let profileGap: CGFloat = Spacing.standard
    static let largeDot: CGFloat = 8
    static let smallDot: CGFloat = 4
    /// Opacity of a plain dot and of the current space's; of a mark on another space's dot.
    static let plainOpacity: Double = 0.3
    static let currentOpacity: Double = 0.42
    static let markOpacity: Double = 0.6
    static let ringWidth: CGFloat = 1.5
    /// Movement within this distance is still a click.
    static let clickSlop: CGFloat = 4
    /// Releasing farther than this from the row cancels a drag.
    static let cancelDistance: CGFloat = 40
    static let cancellingOpacity: Double = 0.4
    /// Distance from either end of the row within which a drag scrolls it, and how far per update.
    static let scrollEdge: CGFloat = 16
    static let scrollStep: CGFloat = 6
}

/// How the row lays out its dots: the width of each, and whether all have their full size.
struct StripDotLayout: Equatable {
    let cell: CGFloat
    let large: Bool

    /// `dots` dots with `gaps` gaps between profiles in a row `width` wide: spread while they fit
    /// at full size, then smaller (all but the current one), then scrolling.
    init(width: CGFloat, dots: Int, gaps: Int) {
        let room = max(width - StripLayout.profileGap * CGFloat(gaps), 0)
        let cell = (room / CGFloat(max(dots, 1))).rounded(.down)
        if cell >= StripLayout.largeMinCell {
            self.cell = cell
            large = true
        } else {
            self.cell = max(cell, StripLayout.smallMinCell)
            large = false
        }
    }
}

/// A dot being dragged along its profile's places.
struct StripDotDrag: Equatable {
    let index: Int
    /// The profile's dots, by index, in their order when the drag began.
    let group: [Int]
    let from: Int
    var to: Int
    /// The copy's leading edge in the row's content, and from there to the pointer.
    var leading: CGFloat
    let grab: CGFloat
    var cancelling = false
    /// Released onto a new place; kept until the moved row arrives.
    var dropped = false
}

@MainActor @Observable
final class SpaceStripModel {
    private(set) var strip: SpaceStrip
    /// The width the dots scroll in.
    var width: CGFloat = 0 {
        didSet { if width != oldValue { reveal() } }
    }
    var scrollX: CGFloat = 0
    var position = ScrollPosition()
    var hovered: Int?
    var pressed: Int?
    var drag: StripDotDrag?
    let rust: RustBridge

    init(strip: SpaceStrip, rust: RustBridge) {
        self.strip = strip
        self.rust = rust
    }

    func apply(_ strip: SpaceStrip) {
        let current = self.strip.dots.first(where: \.current)?.key
        // Indices name other dots once the row changes, so what holds one ends.
        if strip.dots.map(\.key) != self.strip.dots.map(\.key) || drag?.dropped == true {
            drag = nil
            pressed = nil
            hovered = nil
        }
        if self.strip != strip { self.strip = strip }
        if strip.dots.first(where: \.current)?.key != current { reveal() }
    }

    /// The index of the dot with `key`, if the row still has it.
    func index(of key: String) -> Int? {
        strip.dots.firstIndex { $0.key == key }
    }

    var layout: StripDotLayout {
        StripDotLayout(width: width, dots: strip.dots.count, gaps: strip.dots.dropFirst().filter(\.gap).count)
    }

    /// The leading edge of each place in the row's content.
    var places: [CGFloat] {
        let cell = layout.cell
        var x: CGFloat = 0
        return strip.dots.enumerated().map { index, dot in
            if index > 0 && dot.gap { x += StripLayout.profileGap }
            defer { x += cell }
            return x
        }
    }

    var contentWidth: CGFloat {
        (places.last ?? 0) + (strip.dots.isEmpty ? 0 : layout.cell)
    }

    /// Where the dot at `index` shows: its place, or while a drag goes on, the place its profile's
    /// order with the dragged dot at `to` gives it.
    func x(of index: Int) -> CGFloat {
        let places = places
        guard places.indices.contains(index) else { return 0 }
        guard let drag, let slot = drag.group.firstIndex(of: index),
              drag.group.allSatisfy(places.indices.contains), drag.group.indices.contains(drag.from),
              drag.group.indices.contains(drag.to) else { return places[index] }
        var order = drag.group
        order.insert(order.remove(at: drag.from), at: drag.to)
        return places[drag.group[order.firstIndex(of: index) ?? slot]]
    }

    func dot(at x: CGFloat) -> Int? {
        let cell = layout.cell
        return places.indices.first { places[$0] <= x && x < places[$0] + cell }
    }

    /// Scrolls the current dot into view.
    func reveal() {
        guard width > 0, let index = strip.dots.firstIndex(where: \.current) else { return }
        let leading = places[index]
        let trailing = leading + layout.cell
        if leading < scrollX {
            position.scrollTo(x: leading)
        } else if trailing > scrollX + width {
            position.scrollTo(x: trailing - width)
        }
    }

    func beginDrag(_ index: Int, pressedAt x: CGFloat) {
        guard strip.dots.indices.contains(index) else { return }
        let dot = strip.dots[index]
        let group = strip.dots.indices.filter { strip.dots[$0].group == dot.group && !strip.dots[$0].profileDot }
        guard dot.drags, let from = group.firstIndex(of: index) else { return }
        let leading = places[index]
        pressed = nil
        hovered = nil
        drag = StripDotDrag(index: index, group: group, from: from, to: from, leading: leading, grab: x - leading)
    }

    /// Moves the copy with the pointer at `x` in the row's content; the other dots make room.
    func continueDrag(at x: CGFloat, cancelling: Bool) {
        guard var drag else { return }
        let half = layout.cell / 2
        let places = places
        guard drag.group.allSatisfy(places.indices.contains) else { return }
        let centers = drag.group.map { places[$0] + half }
        guard let low = centers.min(), let high = centers.max() else { return }
        drag.leading = min(max(x - drag.grab, low - half), high - half)
        drag.cancelling = cancelling
        let center = drag.leading + half
        let to = centers.indices.min { abs(centers[$0] - center) < abs(centers[$1] - center) } ?? drag.to
        let moved = to != drag.to
        drag.to = to
        if moved {
            withAnimation(reduceMotion ? nil : .easeInOut(duration: Motion.short)) { self.drag = drag }
        } else {
            self.drag = drag
        }
    }

    func endDrag(cancelling: Bool) {
        guard var drag else { return }
        guard !cancelling && drag.to != drag.from else {
            withAnimation(reduceMotion ? nil : .easeInOut(duration: Motion.short)) { self.drag = nil }
            return
        }
        let places = places
        guard drag.group.allSatisfy(strip.dots.indices.contains), strip.dots.indices.contains(drag.index),
              drag.group.indices.contains(drag.to) else {
            self.drag = nil
            return
        }
        drag.dropped = true
        drag.leading = places[drag.group[drag.to]]
        self.drag = drag
        let order = drag.group.map { strip.dots[$0].key }
        rust.spaceStrip(.moveSpace(space: strip.dots[drag.index].key, position: UInt32(drag.to), order: order))
    }

    func cancelDrag() {
        withAnimation(reduceMotion ? nil : .easeInOut(duration: Motion.short)) { drag = nil }
    }

    func press(_ dot: StripDot) {
        rust.spaceStrip(.press(key: dot.key, profile: dot.profileDot))
    }

    func showMenu(of dot: StripDot, at x: CGFloat, y: CGFloat) {
        rust.spaceStrip(.menu(target: .dot(key: dot.key, profile: dot.profileDot), x: x, y: y))
    }

    private var reduceMotion: Bool { NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }
}

struct SpaceStripView: View {
    let model: SpaceStripModel

    var body: some View {
        VStack(spacing: 0) {
            if let profile = model.strip.profile {
                Text(profile)
                    .textRole(.caption)
                    .foregroundStyle(ColorRole.secondaryText)
                    .materialInk()
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .padding(.horizontal, StripLayout.leading + SidebarLayout.iconLeading)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .frame(height: StripLayout.profileLineHeight)
                    .help(profile)
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(model.strip.profileLabel)
                    .accessibilityAddTraits(.isStaticText)
            }
            HStack(spacing: StripLayout.addGap) {
                StripDots(model: model)
                if model.strip.showsAdd {
                    IconButton(L10n.menuNewSpace, symbol: "plus", size: .toolbar) {
                        model.rust.spaceStrip(.newSpace)
                    }
                }
            }
            .padding(.leading, StripLayout.leading)
            .padding(.trailing, model.strip.showsAdd ? StripLayout.addCenterInset - Sizing.toolbarButton / 2 : StripLayout.leading)
            .frame(height: StripLayout.rowHeight)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
    }
}

private struct StripDots: View {
    let model: SpaceStripModel

    var body: some View {
        @Bindable var model = model
        let layout = model.layout
        ScrollView(.horizontal) {
            ZStack(alignment: .topLeading) {
                ForEach(Array(model.strip.dots.enumerated()), id: \.element.key) { index, dot in
                    StripDotCell(model: model, index: index, dot: dot, layout: layout)
                        .offset(x: model.x(of: index))
                        .opacity(model.drag?.index == index ? 0 : 1)
                }
                if let drag = model.drag, model.strip.dots.indices.contains(drag.index) {
                    StripDotCell(model: model, index: drag.index, dot: model.strip.dots[drag.index], layout: layout, copy: true)
                        .offset(x: drag.leading)
                        .opacity(drag.cancelling ? StripLayout.cancellingOpacity : 1)
                        .allowsHitTesting(false)
                        .accessibilityHidden(true)
                }
            }
            .frame(width: max(model.contentWidth, model.width), height: StripLayout.rowHeight, alignment: .topLeading)
        }
        .scrollPosition($model.position)
        .scrollBounceBehavior(.basedOnSize)
        .onScrollGeometryChange(for: CGFloat.self) { $0.contentOffset.x } action: { _, x in model.scrollX = x }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { model.width = $0 }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(L10n.spacesStrip)
    }
}

private struct StripDotCell: View {
    let model: SpaceStripModel
    let index: Int
    let dot: StripDot
    let layout: StripDotLayout
    var copy = false
    @FocusState private var focused: Bool

    var body: some View {
        let hovered = !copy && model.hovered == index
        let pressed = copy || model.pressed == index
        let shape = RoundedRectangle.rounded(Radius.button)
        StripDotMark(dot: dot, large: layout.large)
            .frame(width: layout.cell, height: StripLayout.rowHeight)
            .background {
                if pressed { shape.fill(Fill.selected) }
                if hovered { shape.fill(Fill.hover) }
            }
            // Like a button: in the key view loop with Full Keyboard Access, Space or Return
            // switches, and the ring follows the background. The ring stays inside it, since the
            // row clips anything above and below.
            .focusable(!copy, interactions: .activate)
            .focused($focused)
            .focusEffectDisabled()
            .overlay {
                if focused {
                    shape
                        .strokeBorder(ColorRole.focusRing, lineWidth: Sizing.focusRing)
                        .allowsHitTesting(false)
                }
            }
            .onKeyPress(keys: [.space, .return]) { _ in
                model.press(dot)
                return .handled
            }
            .help(dot.label)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(dot.label)
            .accessibilityAddTraits(dot.current ? [.isButton, .isSelected] : .isButton)
            .accessibilityAction { model.press(dot) }
            .accessibilityAction(.showMenu) {
                let x = model.index(of: dot.key).map { StripLayout.leading + model.x(of: $0) - model.scrollX + layout.cell / 2 }
                model.showMenu(of: dot, at: x ?? StripLayout.leading, y: 0)
            }
    }
}

/// The dot itself: larger and brighter for the current space, colored by its mark.
private struct StripDotMark: View {
    let dot: StripDot
    let large: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var dim = false

    var body: some View {
        let marked = dot.mark != .none
        let diameter = large || dot.current || marked ? StripLayout.largeDot : StripLayout.smallDot
        let opacity = switch (marked, dot.current) {
        case (false, false): StripLayout.plainOpacity
        case (false, true): StripLayout.currentOpacity
        case (true, false): StripLayout.markOpacity
        case (true, true): 1.0
        }
        let color: Color = switch dot.mark {
        case .attention: ColorRole.accent
        case .busy: Color(nsColor: .systemYellow)
        default: ColorRole.text
        }
        Group {
            if dot.mark == .unread {
                Circle().strokeBorder(color.opacity(opacity), lineWidth: StripLayout.ringWidth)
            } else {
                Circle().fill(color.opacity(opacity))
            }
        }
        .frame(width: diameter, height: diameter)
        .opacity(dot.mark == .busy && dim ? SidebarLayout.blinkMinOpacity : 1)
        .onChange(of: dot.mark == .busy, initial: true) { _, busy in
            guard busy, !reduceMotion else {
                dim = false
                return
            }
            withAnimation(.easeInOut(duration: SidebarLayout.blinkDuration).repeatForever(autoreverses: true)) {
                dim = true
            }
        }
    }
}

/// Hosts the row at the bottom of the sidebar. Tracks the pointer itself for the dot under it,
/// presses and drags dots, and opens Rust's menus.
final class SpaceStripHostingView: NSHostingView<SpaceStripView>, SnapshotReceiver {
    let viewID: UInt64
    let model: SpaceStripModel
    /// The dot a press went down on, by key, and where.
    private var press: (key: String, x: CGFloat)?
    private var escapeMonitor: Any?
    private var observers: [NSObjectProtocol] = []
    private var windowObservers: [NSObjectProtocol] = []

    init(viewID: UInt64, model: SpaceStripModel) {
        self.viewID = viewID
        self.model = model
        super.init(rootView: SpaceStripView(model: model))
        sizingOptions = []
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
    required init(rootView: SpaceStripView) { fatalError() }

    @available(*, unavailable)
    required init?(coder: NSCoder) { nil }

    isolated deinit {
        stopWatchingEscape()
        observers.forEach(NotificationCenter.default.removeObserver)
        windowObservers.forEach(NotificationCenter.default.removeObserver)
        noctis_ui_view_closed(viewID)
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
        model.pressed = nil
        stopWatchingEscape()
        if model.drag != nil { model.cancelDrag() }
    }

    func receive(_ json: UnsafePointer<UInt8>?, _ len: Int) {
        guard let strip = decode(SpaceStrip.self, json, len) else { return }
        let keys = model.strip.dots.map(\.key)
        model.apply(strip)
        // A press or drag on a row that changed under it ends.
        if strip.dots.map(\.key) != keys {
            press = nil
            stopWatchingEscape()
        }
        DispatchQueue.main.async { [weak self] in self?.refreshHover() }
    }

    /// The row of dots in this view, top-left origin.
    private var rowRect: CGRect {
        let addRoom = model.strip.showsAdd ? StripLayout.addCenterInset + Sizing.toolbarButton / 2 + StripLayout.addGap : StripLayout.leading
        let top = bounds.height - StripLayout.rowHeight
        return CGRect(x: StripLayout.leading, y: top, width: max(bounds.width - StripLayout.leading - addRoom, 0), height: StripLayout.rowHeight)
    }

    private func topLeft(_ event: NSEvent) -> CGPoint {
        let point = convert(event.locationInWindow, from: nil)
        return isFlipped ? point : CGPoint(x: point.x, y: bounds.height - point.y)
    }

    /// The x of `point` in the row's content.
    private func contentX(_ point: CGPoint) -> CGFloat {
        point.x - rowRect.minX + model.scrollX
    }

    private func dot(at point: CGPoint) -> Int? {
        guard rowRect.contains(point) else { return nil }
        return model.dot(at: contentX(point))
    }

    private func farFromRow(_ point: CGPoint) -> Bool {
        let rect = rowRect
        let dx = max(rect.minX - point.x, point.x - rect.maxX, 0)
        let dy = max(rect.minY - point.y, point.y - rect.maxY, 0)
        return hypot(dx, dy) > StripLayout.cancelDistance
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

    /// Takes the pointer everywhere but New Space, so presses, drags and menus on the dots come
    /// here rather than to the scroll view inside.
    override func hitTest(_ point: NSPoint) -> NSView? {
        guard let hit = super.hitTest(point) else { return nil }
        let local = convert(point, from: superview)
        let topLeft = isFlipped ? local : CGPoint(x: local.x, y: bounds.height - local.y)
        return addRect.contains(topLeft) ? hit : self
    }

    private var addRect: CGRect {
        guard model.strip.showsAdd else { return .null }
        let side = Sizing.toolbarButton
        return CGRect(
            x: bounds.width - StripLayout.addCenterInset - side / 2,
            y: bounds.height - StripLayout.rowHeight / 2 - side / 2,
            width: side,
            height: side
        )
    }

    override func scrollWheel(with event: NSEvent) {
        if let scroll = innerScrollView(in: self) {
            scroll.scrollWheel(with: event)
        } else {
            super.scrollWheel(with: event)
        }
        DispatchQueue.main.async { [weak self] in self?.refreshHover() }
    }

    private func innerScrollView(in view: NSView) -> NSScrollView? {
        for subview in view.subviews {
            if let scroll = subview as? NSScrollView { return scroll }
            if let scroll = innerScrollView(in: subview) { return scroll }
        }
        return nil
    }

    override func mouseDown(with event: NSEvent) {
        if event.modifierFlags.contains(.control) {
            showMenu(for: event)
            return
        }
        // A drag whose release never came ends before a new press.
        if let drag = model.drag, !drag.dropped { endPress() }
        let point = topLeft(event)
        guard let index = dot(at: point) else {
            press = nil
            super.mouseDown(with: event)
            return
        }
        press = (model.strip.dots[index].key, contentX(point))
        model.pressed = index
    }

    override func mouseDragged(with event: NSEvent) {
        guard let press else {
            super.mouseDragged(with: event)
            return
        }
        let point = topLeft(event)
        if model.drag == nil {
            guard let index = model.index(of: press.key) else {
                self.press = nil
                model.pressed = nil
                return
            }
            guard abs(contentX(point) - press.x) >= StripLayout.clickSlop, model.strip.dots[index].drags else {
                model.pressed = dot(at: point) == index ? index : nil
                return
            }
            model.beginDrag(index, pressedAt: press.x)
            guard model.drag != nil else { return }
            watchEscape()
        }
        scrollAtEnds(point)
        model.continueDrag(at: contentX(point), cancelling: farFromRow(point))
    }

    override func mouseUp(with event: NSEvent) {
        guard let press else {
            super.mouseUp(with: event)
            return
        }
        self.press = nil
        model.pressed = nil
        let point = topLeft(event)
        if model.drag != nil {
            stopWatchingEscape()
            model.endDrag(cancelling: farFromRow(point))
        } else if let index = dot(at: point), model.strip.dots[index].key == press.key {
            model.press(model.strip.dots[index])
        }
        refreshHover()
    }

    /// Scrolls the row while the pointer is near either end of it.
    private func scrollAtEnds(_ point: CGPoint) {
        let rect = rowRect
        let room = max(model.contentWidth - model.width, 0)
        let step: CGFloat
        if point.x < rect.minX + StripLayout.scrollEdge {
            step = -StripLayout.scrollStep
        } else if point.x > rect.maxX - StripLayout.scrollEdge {
            step = StripLayout.scrollStep
        } else {
            return
        }
        let target = min(max(model.scrollX + step, 0), room)
        if target != model.scrollX { model.position.scrollTo(x: target) }
    }

    private func watchEscape() {
        escapeMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            guard event.keyCode == SidebarLayout.escapeKeyCode, let self, self.model.drag != nil else { return event }
            self.model.cancelDrag()
            self.press = nil
            self.stopWatchingEscape()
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
        let point = topLeft(event)
        let target: StripTarget
        if let index = dot(at: point) {
            let dot = model.strip.dots[index]
            target = .dot(key: dot.key, profile: dot.profileDot)
        } else if model.strip.profile != nil && point.y < bounds.height - StripLayout.rowHeight {
            target = .profile
        } else {
            target = .empty
        }
        model.rust.spaceStrip(.menu(target: target, x: point.x, y: point.y))
    }

    /// Recomputes the dot under the pointer: none unless this window is the frontmost there.
    func refreshHover() {
        guard let window, !isHidden, model.drag == nil else {
            model.hovered = nil
            return
        }
        let screenPoint = NSEvent.mouseLocation
        let frontmost = NSWindow.windowNumber(at: screenPoint, belowWindowWithWindowNumber: 0) == window.windowNumber
        let local = convert(window.convertPoint(fromScreen: screenPoint), from: nil)
        let point = isFlipped ? local : CGPoint(x: local.x, y: bounds.height - local.y)
        let hovered = frontmost ? dot(at: point) : nil
        if model.hovered != hovered { model.hovered = hovered }
    }
}

/// Makes the row of space dots for view `view` from a JSON `SpaceStrip`; returns a +1 retained
/// NSView, or null if it cannot be read.
@_cdecl("noctis_ui_space_strip_view")
public func noctisUISpaceStripView(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) -> UnsafeMutableRawPointer? {
    guard let strip = decode(SpaceStrip.self, json, len) else { return nil }
    let model = SpaceStripModel(strip: strip, rust: RustBridge(view: view))
    let host = SpaceStripHostingView(viewID: view, model: model)
    host.translatesAutoresizingMaskIntoConstraints = false
    return Unmanaged.passRetained(host as NSView).toOpaque()
}
