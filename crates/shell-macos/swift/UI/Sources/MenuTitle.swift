// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit

/// The widest title a pop-up button shows whole.
private let menuTitleWidth: CGFloat = 240

/// The widest line of code shown whole.
private let codeLineWidth: CGFloat = 420

/// `title`, with its middle cut out when it is too wide: a pop-up button is as wide as its widest
/// title, and a name the user chose has no limit.
@MainActor
func menuTitle(_ title: String) -> String {
    cutMiddle(title, to: menuTitleWidth, in: .systemFont(ofSize: NSFont.systemFontSize))
}

/// `line` of code on one line, with its middle cut out when it is too wide.
@MainActor
func codeLine(_ line: String) -> String {
    cutMiddle(line, to: codeLineWidth, in: .monospacedSystemFont(ofSize: NSFont.systemFontSize, weight: .regular))
}

private func cutMiddle(_ title: String, to width: CGFloat, in font: NSFont) -> String {
    func fits(_ text: String) -> Bool { (text as NSString).size(withAttributes: [.font: font]).width <= width }
    if fits(title) { return title }
    func cut(_ kept: Int) -> String { "\(title.prefix((kept + 1) / 2))…\(title.suffix(kept / 2))" }
    var fitting = 0
    var tooLong = title.count
    while tooLong - fitting > 1 {
        let kept = (fitting + tooLong) / 2
        if fits(cut(kept)) { fitting = kept } else { tooLong = kept }
    }
    return cut(fitting)
}
