// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import CoreGraphics

/// Heights and sizes of parts, and the few widths a screen is laid out with. Other widths come
/// from the content.
public enum Sizing {
    /// Buttons and popups beside the system controls.
    public static let control: CGFloat = 24
    /// Large buttons.
    public static let controlLarge: CGFloat = 32
    /// Input fields and search fields.
    public static let field: CGFloat = 28
    /// The large search field of a screen built around one search.
    public static let fieldLarge: CGFloat = 48
    /// Bars that float in a toolbar: an address bar, a find bar.
    public static let floatingBar: CGFloat = 28
    /// List rows.
    public static let row: CGFloat = 32
    /// Icon buttons in content.
    public static let iconButton: CGFloat = 22
    /// Icon buttons in a toolbar.
    public static let toolbarButton: CGFloat = 28
    /// Icons in rows (favicons, symbols).
    public static let icon: CGFloat = 16
    /// Horizontal padding of a button's title.
    public static let buttonPadding: CGFloat = 12
    /// A tile's width (a shortcut on a new tab page); its height follows its content.
    public static let tile: CGFloat = 120
    /// The icon square at the top of a tile.
    public static let tileIcon: CGFloat = 56
    /// The width a help popover's text wraps at.
    public static let helpText: CGFloat = 260
    /// A field in a form row.
    public static let formField: CGFloat = 240
    /// The narrowest cell of a `ChoiceGrid`; cells wrap onto more lines below it.
    public static let choiceCell: CGFloat = 150
    /// The app's icon on a page that greets.
    public static let appIcon: CGFloat = 112
    /// The narrowest button in a bar of steps (Back, Skip, Continue), so they line up.
    public static let barButton: CGFloat = 96
    /// The narrowest main button of a page that greets.
    public static let largeButton: CGFloat = 180
    /// A drawn preview of a browser window.
    public static let previewWidth: CGFloat = 340
    public static let previewHeight: CGFloat = 230
    /// A dot of a `StepIndicator`.
    public static let stepDot: CGFloat = 7
    /// A sidebar, or a list of categories beside a screen's content.
    public static let sidebar: CGFloat = 240
    /// The widest a form grows; it is centered in wider space.
    public static let formWidth: CGFloat = 720
    /// The column of a screen built around one search: its field and what follows it.
    public static let searchWidth: CGFloat = 640
    /// The keyboard focus ring's width.
    public static let focusRing: CGFloat = 3
    /// Opacity of a disabled part.
    public static let disabledOpacity: Double = 0.4
    /// A switch's track.
    public static let switchWidth: CGFloat = 44
    public static let switchHeight: CGFloat = 24
    /// The gap between a switch's knob and its track.
    public static let switchKnobInset: CGFloat = 2
    /// Opacity of a pressed primary button.
    public static let pressedOpacity: Double = 0.75

    static let all: [(String, CGFloat)] = [
        ("control", control), ("controlLarge", controlLarge), ("field", field),
        ("fieldLarge", fieldLarge), ("floatingBar", floatingBar), ("row", row),
        ("iconButton", iconButton), ("toolbarButton", toolbarButton), ("icon", icon),
        ("tile", tile), ("tileIcon", tileIcon), ("switchWidth", switchWidth), ("switchHeight", switchHeight),
        ("appIcon", appIcon), ("stepDot", stepDot),
    ]

    static let widths: [(String, CGFloat)] = [
        ("barButton", barButton), ("largeButton", largeButton), ("previewWidth", previewWidth),
        ("helpText", helpText), ("formField", formField), ("sidebar", sidebar), ("searchWidth", searchWidth), ("formWidth", formWidth),
    ]
}
