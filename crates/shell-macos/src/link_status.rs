// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! カーソルを乗せたリンクの URL を、ページの左下に Liquid Glass で出す表示。

use crate::ui::FloatingGlass;
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSColor, NSFont, NSLineBreakMode, NSTextField, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

/// 高さ
pub const HEIGHT: f64 = 26.0;

/// ページの左下の角からの間隔
pub const MARGIN: f64 = 8.0;

/// 幅の上限（ページの幅に対する割合）。長い URL は途中を省略する
pub const MAX_WIDTH_RATIO: f64 = 0.6;

/// 文字の左右の余白
const PADDING: f64 = 12.0;

/// 角の丸み（高さの半分のカプセル形。ページ内検索のバーとそろえる）
const CORNER_RADIUS: f64 = HEIGHT / 2.0;

pub struct LinkStatus {
    pub glass: FloatingGlass,
    pub view: Retained<NSView>,
    label: Retained<NSTextField>,
}

impl LinkStatus {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(HEIGHT, HEIGHT));
        // ページの上に浮かぶ表示なので Liquid Glass にする。
        // Glass に入ると保証されるのは contentView だけなので、文字は content の中に置く
        let glass = FloatingGlass::new(mtm, frame, CORNER_RADIUS);
        let view = glass.view.clone();
        view.setHidden(true);
        let content = NSView::initWithFrame(NSView::alloc(mtm), frame);
        glass.glass.setContentView(Some(&content));

        let label = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        label.setFont(Some(&NSFont::systemFontOfSize(
            NSFont::smallSystemFontSize(),
        )));
        label.setTextColor(Some(&NSColor::secondaryLabelColor()));
        // 長い URL は、ドメインと末尾が見えるように途中を省略する
        label.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
        label.setTranslatesAutoresizingMaskIntoConstraints(false);
        content.addSubview(&label);
        for constraint in [
            label
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&content.leadingAnchor(), PADDING),
            label
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&content.trailingAnchor(), -PADDING),
            label
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
        ] {
            constraint.setActive(true);
        }
        Self { glass, view, label }
    }

    /// URL を出す（None なら隠す）
    pub fn set_url(&self, url: Option<&str>) {
        match url {
            Some(url) => {
                self.label.setStringValue(&NSString::from_str(url));
                if self.view.isHidden() {
                    self.glass.refresh_theme();
                }
                self.view.setHidden(false);
            }
            None => self.view.setHidden(true),
        }
    }

    /// `area`（ページの領域）の左下に置く。幅は文字に合わせ、上限を超えたら途中を省略する
    pub fn layout(&self, area: NSRect) {
        let text_width = self.label.intrinsicContentSize().width;
        let max_width = (area.size.width * MAX_WIDTH_RATIO).max(HEIGHT);
        let width = (text_width + 2.0 * PADDING).clamp(HEIGHT, max_width);
        self.view.setFrame(NSRect::new(
            NSPoint::new(area.origin.x + MARGIN, area.origin.y + MARGIN),
            NSSize::new(width, HEIGHT),
        ));
    }
}
