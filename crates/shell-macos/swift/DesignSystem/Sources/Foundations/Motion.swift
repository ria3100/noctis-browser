// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Animations by role. Each role also says what happens with Reduce Motion: anything that moves
/// or changes shape becomes a cross-fade or happens at once; color changes stay.
public enum Motion: CaseIterable, Sendable {
    /// Hover fills and color changes.
    case hover
    /// Release after a press (the press itself shows at once).
    case press
    /// Content appearing or disappearing in place.
    case fade
    /// Rows sliding, a sidebar opening.
    case slide
    /// Glass shapes turning into each other (address bar to palette, a bar growing from its
    /// corner); also panels showing and hiding.
    case morph

    /// Short and standard durations of the scale.
    public static let short: Double = 0.15
    public static let standard: Double = 0.25
    /// How long an item that was searched for or linked to stays highlighted before it fades.
    public static let highlightHold: Double = 1.2
    /// How much springs overshoot. Low: shapes settle without wobbling.
    static let bounce: Double = 0.15

    /// The animation for this role, or what replaces it with Reduce Motion (nil: at once).
    public func animation(reduceMotion: Bool, slowdown: Double = 1) -> Animation? {
        switch (self, reduceMotion) {
        case (.hover, _): .easeOut(duration: Self.short * slowdown)
        case (.press, false): .spring(duration: Self.short * slowdown, bounce: 0)
        case (.press, true): nil
        case (.fade, _): .easeInOut(duration: Self.short * slowdown)
        case (.slide, false): .easeInOut(duration: Self.standard * slowdown)
        case (.slide, true): nil
        case (.morph, false): .spring(duration: Self.standard * slowdown, bounce: Self.bounce)
        case (.morph, true): .easeInOut(duration: Self.short * slowdown)
        }
    }

    /// Whether the role still moves things with Reduce Motion on. When it does not, parts swap
    /// with a fade instead of changing shape.
    public func moves(reduceMotion: Bool) -> Bool {
        switch self {
        case .hover, .fade: false
        case .press, .slide, .morph: !reduceMotion
        }
    }

    var name: String {
        switch self {
        case .hover: "Hover"
        case .press: "Press"
        case .fade: "Fade"
        case .slide: "Slide"
        case .morph: "Morph"
        }
    }
}

/// Slows every role's animation, for checking motion frame by frame.
extension EnvironmentValues {
    @Entry public var motionSlowdown: Double = 1
}

private struct MotionModifier<Value: Equatable>: ViewModifier {
    let motion: Motion
    let value: Value
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.motionSlowdown) private var slowdown

    func body(content: Content) -> some View {
        content.animation(motion.animation(reduceMotion: reduceMotion, slowdown: slowdown), value: value)
    }
}

extension View {
    /// Animates changes of `value` with a motion role, following Reduce Motion.
    public func animation(_ motion: Motion, value: some Equatable) -> some View {
        modifier(MotionModifier(motion: motion, value: value))
    }
}

/// Runs a change with a motion role's animation (for code outside a view, which passes the
/// system setting itself).
@MainActor
public func withMotion<Result>(_ motion: Motion, reduceMotion: Bool, slowdown: Double = 1, _ body: () throws -> Result) rethrows -> Result {
    try withAnimation(motion.animation(reduceMotion: reduceMotion, slowdown: slowdown), body)
}
