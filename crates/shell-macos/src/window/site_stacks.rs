// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! サイドバーで、同じサイトのタブを見出しの下にまとめる。
//!
//! ピン留めとフォルダの外のタブのうち、ホスト名（先頭の www. を除く）が同じものが `STACK_MIN` 以上あれば、
//! 最初のタブの位置に見出し（ファビコン・名前・件数）を置き、その下に字下げして並べる。
//! 一度まとめたら、2 つに減ってもまとめたまま（1 つになると戻す。閉じるたびに並びが変わらないように）。
//! 見出しの名前は、タブの題名が共通に持つサイト名（「… - GitHub」の GitHub）、なければホスト名。
//! 見出しは押すとたたむ（たたんでいるかはウィンドウごとで、保存しない）。
//! 設定の「タブ」で切り替えられ（既定は入）、見出しの右クリックの「このサイトはまとめない」で外したサイトは保存する。
//! プライベートウィンドウではまとめない（フォルダと同じ）。

use std::collections::{HashMap, HashSet};

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSBoxType, NSColor, NSImage, NSImageView, NSLineBreakMode, NSMenu, NSMenuItem,
    NSStackView, NSTextField, NSTitlePosition, NSView,
};
use objc2_foundation::{NSArray, NSSize, NSString, NSUserDefaults};

use super::sidebar::{FAVICON_SIZE, TabRow, default_favicon};
use super::tab_groups::{FOLDER_HEADER_HEIGHT, FolderHeaderView};
use super::{Tab, TabId, WindowController, all_controllers, save_all_sessions};
use crate::cocoa::{TargetAction, WebViewExt, menu_item, set_represented_object};
use crate::ui::{is_same_object, symbol_image};

/// まとめ始めるタブの数
const STACK_MIN: usize = 3;

/// 一度まとめたものを、まとめたままにする最小のタブの数
const STACK_KEEP: usize = 2;

/// 設定「同じサイトのタブをまとめる」（NSUserDefaults のキー。保存していなければ入）
const DEFAULTS_ENABLED: &str = "TabStacks";

/// 「このサイトはまとめない」にしたホスト名（NSUserDefaults のキー。文字列の配列）
const DEFAULTS_NEVER: &str = "TabStacksNever";

/// 題名の中で、ページの名前とサイト名を分ける区切り（前後に空白のある | · – — - か、後ろに空白のある :）
const SEPARATORS: [&str; 6] = [" | ", " · ", " – ", " — ", " - ", ": "];

/// ウィンドウごとの、まとめの状態
#[derive(Default)]
pub(crate) struct SiteStacks {
    /// スペースごとの、いままとめているホスト名（次に並べるときに、2 つまで減ってもまとめたままにするため）
    stacked: HashMap<String, HashSet<String>>,
    /// たたんでいるもの（スペースの ID とホスト名）
    collapsed: HashSet<(String, String)>,
    headers: Vec<StackHeader>,
    /// まとめに入っているタブと、そのまとめ（ホスト名と見出しの名前）
    members: HashMap<TabId, (String, String)>,
}

/// サイドバーのまとめの見出し
struct StackHeader {
    space: String,
    host: String,
    view: Retained<FolderHeaderView>,
    icon: Retained<NSImageView>,
    title: Retained<NSTextField>,
    count: Retained<NSTextField>,
    chevron: Retained<NSImageView>,
}

/// まとめるときに使うホスト名（http・https のページだけ。先頭の www. を除き、小文字にする）
pub(crate) fn site_host(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    Some(
        host.strip_prefix("www.")
            .map_or_else(|| host.clone(), str::to_owned),
    )
}

/// いままとめるホスト名。`STACK_MIN` 以上あるものと、前にまとめていて `STACK_KEEP` 以上残っているもの
fn next_stacked<'a>(
    hosts: impl Iterator<Item = &'a String>,
    previous: &HashSet<String>,
    never: &[String],
) -> HashSet<String> {
    let mut counts: HashMap<&String, usize> = HashMap::new();
    for host in hosts {
        *counts.entry(host).or_default() += 1;
    }
    counts
        .into_iter()
        .filter(|(host, count)| {
            !never.contains(host)
                && (*count >= STACK_MIN || (*count >= STACK_KEEP && previous.contains(*host)))
        })
        .map(|(host, _)| host.clone())
        .collect()
}

/// 題名を、区切りで分けた最初と最後の部分にする（区切りがなければ None）
fn title_ends(title: &str) -> Option<(&str, &str)> {
    let first = SEPARATORS
        .iter()
        .filter_map(|s| title.find(s).map(|i| (i, s.len())))
        .min_by_key(|(i, _)| *i)?;
    let last = SEPARATORS
        .iter()
        .filter_map(|s| title.rfind(s).map(|i| (i, s.len())))
        .max_by_key(|(i, _)| *i)?;
    Some((title[..first.0].trim(), title[last.0 + last.1..].trim()))
}

/// 英数字だけを小文字で残したもの（題名の部分とホスト名を比べるため）
fn normalized(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// 題名の、名前の候補になる部分（区切りがあれば最初と最後の部分、なければ題名そのもの）
fn title_candidates(title: &str) -> Vec<&str> {
    match title_ends(title) {
        Some((first, last)) if first == last => vec![first],
        Some((first, last)) => vec![first, last],
        None => vec![title.trim()],
    }
}

/// 見出しの名前。次の順に選び、どれもなければホスト名にする。
/// 1. 題名の部分のうち、ホスト名の一部（github.com の github など。最後のラベルを除く）と同じもの（「GitHub」）
/// 2. 区切りのある題名の最初か最後の部分のうち、すべてのタブが共通に持つもの
///    （一部のタブだけに共通する「Pull requests」などは、サイトの名前とは限らないので使わない）
fn stack_name(titles: &[String], host: &str) -> String {
    let labels: Vec<String> = {
        let parts: Vec<&str> = host.split('.').collect();
        parts[..parts.len().saturating_sub(1)]
            .iter()
            .map(|l| normalized(l))
            .filter(|l| l.len() >= 3)
            .collect()
    };
    let site = titles
        .iter()
        .flat_map(|t| title_candidates(t))
        .find(|c| labels.contains(&normalized(c)));
    if let Some(site) = site {
        return site.to_owned();
    }
    let ends: Vec<Option<(&str, &str)>> = titles.iter().map(|t| title_ends(t)).collect();
    // index 0 は最初の部分、1 は最後の部分
    let shared = |index: usize| -> Option<String> {
        let pick = |(first, last): (&str, &str)| if index == 0 { first } else { last }.to_owned();
        let name = pick((*ends.first()?)?);
        (!name.is_empty() && ends.iter().all(|e| e.is_some_and(|e| pick(e) == name)))
            .then_some(name)
    };
    shared(1)
        .or_else(|| shared(0))
        .unwrap_or_else(|| host.to_owned())
}

/// まとめに入ったタブの題名から、見出しの名前の部分を除いたもの（前後の両方にあれば両方除く。
/// 除くと空になるならそのまま）
fn stripped_title(title: &str, name: &str) -> String {
    let mut rest = title.trim();
    // 最後の部分が名前なら、最後の区切りから後ろを除く
    if let Some((_, last)) = title_ends(rest)
        && last == name
        && let Some(i) = SEPARATORS.iter().filter_map(|s| rest.rfind(s)).max()
    {
        rest = rest[..i].trim();
    }
    // 最初の部分が名前なら、最初の区切りまでを除く
    if let Some((first, _)) = title_ends(rest)
        && first == name
        && let Some((i, len)) = SEPARATORS
            .iter()
            .filter_map(|s| rest.find(s).map(|i| (i, s.len())))
            .min_by_key(|(i, _)| *i)
    {
        rest = rest[i + len..].trim();
    }
    if rest.is_empty() {
        title.to_owned()
    } else {
        rest.to_owned()
    }
}

/// 同じサイトのタブをまとめるか
pub(crate) fn enabled() -> bool {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(DEFAULTS_ENABLED);
    defaults.objectForKey(&key).is_none() || defaults.boolForKey(&key)
}

pub(crate) fn set_enabled(enabled: bool) {
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(enabled, &NSString::from_str(DEFAULTS_ENABLED));
    refresh_all();
}

/// 「このサイトはまとめない」にしたホスト名
pub(crate) fn never_stacked() -> Vec<String> {
    NSUserDefaults::standardUserDefaults()
        .stringArrayForKey(&NSString::from_str(DEFAULTS_NEVER))
        .map_or_else(Vec::new, |hosts| {
            hosts.iter().map(|h| h.to_string()).collect()
        })
}

fn save_never(hosts: &[String]) {
    let array = NSArray::from_retained_slice(
        &hosts
            .iter()
            .map(|h| NSString::from_str(h))
            .collect::<Vec<_>>(),
    );
    // SAFETY: NSString の配列（プロパティリストとして保存できる値）を入れる
    unsafe {
        NSUserDefaults::standardUserDefaults()
            .setObject_forKey(Some(&array), &NSString::from_str(DEFAULTS_NEVER));
    }
}

/// 設定の「まとめないサイト」の「すべて解除」
pub(crate) fn clear_never_stacked() {
    NSUserDefaults::standardUserDefaults().removeObjectForKey(&NSString::from_str(DEFAULTS_NEVER));
    refresh_all();
}

/// 見出しの右クリックの「このサイトはまとめない」
pub(crate) fn never_stack_site(sender: &NSMenuItem) {
    if let Some((_, host)) = parse_stack_key(sender) {
        let mut hosts = never_stacked();
        if !hosts.contains(&host) {
            hosts.push(host);
            save_never(&hosts);
        }
        refresh_all();
    }
}

/// すべてのウィンドウのサイドバーと設定を作り直す
fn refresh_all() {
    for controller in all_controllers() {
        controller.refresh_tab_list();
        controller.refresh_settings_pane(super::settings_window::Pane::Tabs);
    }
}

/// メニューの項目に持たせる、まとめを示す文字列（スペースの ID とホスト名）
fn stack_key(space: &str, host: &str) -> Retained<NSString> {
    NSString::from_str(&format!("{space}\t{host}"))
}

fn parse_stack_key(sender: &NSMenuItem) -> Option<(String, String)> {
    let key = sender
        .representedObject()?
        .downcast::<NSString>()
        .ok()?
        .to_string();
    let (space, host) = key.split_once('\t')?;
    Some((space.to_owned(), host.to_owned()))
}

/// タブのページの URL（スリープ中は保存した URL）
fn tab_url(tab: &Tab) -> String {
    match &tab.pending {
        Some(pending) => pending.url.clone(),
        None => tab
            .web_view
            .url()
            .and_then(|u| u.absoluteString())
            .map_or_default(|u| u.to_string()),
    }
}

/// タブの題名（スリープ中は保存した題名）
fn tab_title(tab: &Tab) -> String {
    match &tab.pending {
        Some(pending) => pending.title.clone(),
        None => crate::webkit::tab_label(&tab.web_view),
    }
}

impl WindowController {
    /// 設定の「タブ」の、同じサイトのタブをまとめる行（まとめないサイトがあれば、その行も）
    pub(super) fn site_stack_rows(&self) -> Vec<super::settings_window::Row> {
        let mut rows = vec![super::settings_window::Row {
            title: "同じサイトのタブをまとめる".into(),
            description: Some(
                "ピン留めとフォルダの外で、同じサイトのタブが 3 つ以上あれば、見出しの下にまとめます（1 つになると戻します）"
                    .into(),
            ),
            control: self.settings_switch(enabled(), sel!(tabStacksChanged:)),
        }];
        let never = never_stacked();
        if !never.is_empty() {
            rows.push(super::settings_window::Row {
                title: "まとめないサイト".into(),
                description: Some(never.join("、")),
                control: self.settings_button("すべて解除", sel!(clearNeverStack:)),
            });
        }
        rows
    }

    /// 並べ直す前に呼ぶ（まとめに入っているタブを数え直す）
    pub(crate) fn begin_site_stacks(&self) {
        self.ivars().site_stacks.borrow_mut().members.clear();
    }

    /// スペースの、ピン留めとフォルダの外のタブ（`loose`）を並べる。同じサイトのものはまとめる
    #[expect(
        clippy::too_many_arguments,
        reason = "arrange_tab_list の並べる途中の状態をそのまま受け取る"
    )]
    pub(crate) fn push_loose_rows(
        &self,
        tab_list: &NSStackView,
        order: &mut Vec<Retained<NSView>>,
        space: &str,
        loose: &[(&Tab, &TabRow)],
        hidden: bool,
        split_shown: &mut bool,
        text_alpha: f64,
        keep: &mut Vec<(String, String)>,
    ) {
        let on = enabled();
        // Split View の組のタブは、組のまま並べるのでまとめない
        let hosts: Vec<Option<String>> = loose
            .iter()
            .map(|(tab, _)| {
                (on && self.split_partner_of(tab.id).is_none())
                    .then(|| site_host(&tab_url(tab)))
                    .flatten()
            })
            .collect();
        let stacked = {
            let mut stacks = self.ivars().site_stacks.borrow_mut();
            let previous = stacks.stacked.get(space).cloned().unwrap_or_default();
            let stacked = next_stacked(hosts.iter().flatten(), &previous, &never_stacked());
            stacks.stacked.insert(space.to_owned(), stacked.clone());
            stacked
        };
        let mut shown: HashSet<&String> = HashSet::new();
        for (entry, host) in loose.iter().zip(&hosts) {
            let Some(host) = host.as_ref().filter(|h| stacked.contains(*h)) else {
                self.push_tab_row(order, *entry, hidden, split_shown);
                continue;
            };
            // まとめは最初のタブの位置に置き、残りのタブもそこに並べる
            if !shown.insert(host) {
                continue;
            }
            let members: Vec<&(&Tab, &TabRow)> = loose
                .iter()
                .zip(&hosts)
                .filter(|(_, h)| h.as_ref() == Some(host))
                .map(|(m, _)| m)
                .collect();
            let titles: Vec<String> = members.iter().map(|(t, _)| tab_title(t)).collect();
            let name = stack_name(&titles, host);
            let collapsed = {
                let mut stacks = self.ivars().site_stacks.borrow_mut();
                for (tab, _) in &members {
                    stacks.members.insert(tab.id, (host.clone(), name.clone()));
                }
                stacks.collapsed.contains(&(space.to_owned(), host.clone()))
            };
            let favicon = members[0].0.favicon.clone().unwrap_or_else(default_favicon);
            let header = self.stack_header(tab_list, space, host);
            self.refresh_stack_header(
                &header,
                &name,
                members.len(),
                &favicon,
                collapsed,
                text_alpha,
            );
            header.setHidden(hidden);
            order.push(Retained::into_super(Retained::into_super(header)));
            for member in members {
                self.push_tab_row(order, *member, hidden || collapsed, split_shown);
            }
            keep.push((space.to_owned(), host.clone()));
        }
    }

    /// まとめに入っているタブなら、見出しの名前（行の題名から省く）
    pub(crate) fn site_stack_name(&self, id: TabId) -> Option<String> {
        self.ivars()
            .site_stacks
            .borrow()
            .members
            .get(&id)
            .map(|(_, name)| name.clone())
    }

    /// まとめに入っているタブの題名（見出しの名前の部分を省く）
    pub(crate) fn stacked_label(&self, id: TabId, label: String) -> String {
        match self.site_stack_name(id) {
            Some(name) => stripped_title(&label, &name),
            None => label,
        }
    }

    /// なくなったまとめの見出しを外す
    pub(crate) fn prune_stack_headers(&self, keep: &[(String, String)]) {
        self.ivars().site_stacks.borrow_mut().headers.retain(|h| {
            let alive = keep
                .iter()
                .any(|(s, host)| *s == h.space && *host == h.host);
            if !alive {
                h.view.removeFromSuperview();
            }
            alive
        });
    }

    /// まとめの見出しを押した（フォルダの見出しでなければ呼ばれる）。見つかったら true
    pub(crate) fn toggle_stack_of_header(&self, view: &FolderHeaderView) -> bool {
        let key = {
            let stacks = self.ivars().site_stacks.borrow();
            stacks
                .headers
                .iter()
                .find(|h| is_same_object(&*h.view, view))
                .map(|h| (h.space.clone(), h.host.clone()))
        };
        let Some(key) = key else {
            return false;
        };
        {
            let mut stacks = self.ivars().site_stacks.borrow_mut();
            if !stacks.collapsed.remove(&key) {
                stacks.collapsed.insert(key);
            }
        }
        self.refresh_tab_list();
        true
    }

    /// タブの入ったまとめを、たたんでいれば開く（タブに切り替えたとき）
    pub(crate) fn reveal_tab_stack(&self, id: TabId) {
        let opened = {
            let mut stacks = self.ivars().site_stacks.borrow_mut();
            let space = self
                .ivars()
                .tabs
                .borrow()
                .iter()
                .find(|t| t.id == id)
                .and_then(|t| t.space.clone());
            match (space, stacks.members.get(&id).map(|(host, _)| host.clone())) {
                (Some(space), Some(host)) => stacks.collapsed.remove(&(space, host)),
                _ => false,
            }
        };
        if opened {
            self.refresh_tab_list();
        }
    }

    /// まとめに入っているタブ（`space` の、ピン留めとフォルダの外の、`host` のもの）
    fn stack_members(&self, space: &str, host: &str) -> Vec<TabId> {
        self.ivars()
            .site_stacks
            .borrow()
            .members
            .iter()
            .filter(|(_, (h, _))| h == host)
            .map(|(id, _)| *id)
            .filter(|id| {
                self.ivars()
                    .tabs
                    .borrow()
                    .iter()
                    .any(|t| t.id == *id && t.space.as_deref() == Some(space))
            })
            .collect()
    }

    /// 見出しの右クリックの「まとめて閉じる」
    pub(crate) fn close_tab_stack(&self, sender: &NSMenuItem) {
        if let Some((space, host)) = parse_stack_key(sender) {
            for id in self.stack_members(&space, &host) {
                self.close_tab_by_id(id);
            }
        }
    }

    /// 見出しの右クリックの「新しいフォルダに移す」。見出しの名前のフォルダを作って、タブを入れる
    pub(crate) fn move_tab_stack_to_folder(&self, sender: &NSMenuItem) {
        let Some((space, host)) = parse_stack_key(sender) else {
            return;
        };
        let members = self.stack_members(&space, &host);
        let Some(name) = members.first().and_then(|id| self.site_stack_name(*id)) else {
            return;
        };
        let folder = super::tab_groups::create_folder(&space, &name);
        for tab in self.ivars().tabs.borrow_mut().iter_mut() {
            if members.contains(&tab.id) {
                tab.pinned = false;
                tab.folder = Some(folder.clone());
            }
        }
        for controller in all_controllers() {
            controller.sort_tabs_by_space();
            controller.refresh_tab_list();
        }
        save_all_sessions();
    }

    /// まとめの見出し（なければ作る）
    fn stack_header(
        &self,
        tab_list: &NSStackView,
        space: &str,
        host: &str,
    ) -> Retained<FolderHeaderView> {
        let existing = self
            .ivars()
            .site_stacks
            .borrow()
            .headers
            .iter()
            .find(|h| h.space == space && h.host == host)
            .map(|h| h.view.clone());
        if let Some(view) = existing {
            return view;
        }
        let header = self.make_stack_header(tab_list, space, host);
        let view = header.view.clone();
        self.ivars().site_stacks.borrow_mut().headers.push(header);
        view
    }

    /// 見出しの名前・件数・ファビコン・▸ / ▾ を合わせる
    fn refresh_stack_header(
        &self,
        view: &FolderHeaderView,
        name: &str,
        count: usize,
        favicon: &NSImage,
        collapsed: bool,
        text_alpha: f64,
    ) {
        let stacks = self.ivars().site_stacks.borrow();
        let Some(header) = stacks
            .headers
            .iter()
            .find(|h| is_same_object(&*h.view, view))
        else {
            return;
        };
        header.title.setStringValue(&NSString::from_str(name));
        header
            .count
            .setStringValue(&NSString::from_str(&count.to_string()));
        header.icon.setImage(Some(favicon));
        for part in [&*header.title, &*header.count] {
            part.setAlphaValue(text_alpha);
        }
        header.chevron.setAlphaValue(text_alpha);
        let (symbol, label) = if collapsed {
            ("chevron.right", "開く")
        } else {
            ("chevron.down", "たたむ")
        };
        header
            .chevron
            .setImage(symbol_image(symbol, label).as_deref());
        let tooltip = format!("{name}（{} のタブ {count} 個）", header.host);
        header.view.setToolTip(Some(&NSString::from_str(&tooltip)));
        header
            .view
            .setAccessibilityLabel(Some(&NSString::from_str(&tooltip)));
    }

    fn make_stack_header(&self, tab_list: &NSStackView, space: &str, host: &str) -> StackHeader {
        let mtm = self.mtm();
        // SAFETY: FolderHeaderView は NSBox の子クラスで、init で使える状態になる
        let view: Retained<FolderHeaderView> =
            unsafe { msg_send![FolderHeaderView::alloc(mtm), init] };
        view.setBoxType(NSBoxType::Custom);
        view.setTitlePosition(NSTitlePosition::NoTitle);
        view.setBorderWidth(0.0);
        view.setFillColor(&NSColor::clearColor());
        view.setContentViewMargins(NSSize::new(0.0, 0.0));
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        let icon = NSImageView::new(mtm);
        let title = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        title.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        title.setTextColor(Some(&NSColor::secondaryLabelColor()));
        title.setContentCompressionResistancePriority_forOrientation(
            1.0,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        let count = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        count.setTextColor(Some(&NSColor::tertiaryLabelColor()));
        let chevron = NSImageView::new(mtm);
        chevron.setContentTintColor(Some(&NSColor::tertiaryLabelColor()));
        let views: [&NSView; 4] = [&icon, &title, &count, &chevron];
        let stack = NSStackView::stackViewWithViews(&NSArray::from_slice(&views), mtm);
        stack.setSpacing(8.0);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        let content = view.contentView().expect("NSBox has a content view");
        content.addSubview(&stack);
        tab_list.addArrangedSubview(&view);
        for constraint in [
            view.heightAnchor()
                .constraintEqualToConstant(FOLDER_HEADER_HEIGHT),
            view.widthAnchor()
                .constraintEqualToAnchor(&tab_list.widthAnchor()),
            icon.widthAnchor().constraintEqualToConstant(FAVICON_SIZE),
            icon.heightAnchor().constraintEqualToConstant(FAVICON_SIZE),
            stack
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&content.leadingAnchor(), 10.0),
            stack
                .trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(&content.trailingAnchor(), -8.0),
            stack
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
        ] {
            constraint.setActive(true);
        }
        let menu = NSMenu::new(mtm);
        for (title, action) in [
            ("まとめて閉じる", sel!(closeTabStack:)),
            ("新しいフォルダに移す", sel!(moveTabStackToFolder:)),
            ("このサイトはまとめない", sel!(neverStackSite:)),
        ] {
            let item = menu_item(mtm, title, None, "");
            item.set_target_action(self, action);
            set_represented_object(&item, &stack_key(space, host));
            menu.addItem(&item);
        }
        // SAFETY: 見出しのビューが右クリックで出すメニューを入れるだけ（見出しが持つ）
        unsafe { view.setMenu(Some(&menu)) };
        StackHeader {
            space: space.to_owned(),
            host: host.to_owned(),
            view,
            icon,
            title,
            count,
            chevron,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_ignore_www_and_non_web() {
        assert_eq!(
            site_host("https://www.GitHub.com/a").as_deref(),
            Some("github.com")
        );
        assert_eq!(
            site_host("https://docs.google.com/").as_deref(),
            Some("docs.google.com")
        );
        assert_eq!(site_host("about:blank"), None);
        assert_eq!(site_host("noctis://settings"), None);
    }

    #[test]
    fn stacks_from_three_and_keeps_two() {
        let hosts: Vec<String> = ["a.com", "a.com", "b.com", "b.com", "b.com"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let stacked = next_stacked(hosts.iter(), &HashSet::new(), &[]);
        assert_eq!(stacked, HashSet::from(["b.com".to_owned()]));
        // 前にまとめていた a.com は 2 つでもまとめたまま
        let previous = HashSet::from(["a.com".to_owned()]);
        assert!(next_stacked(hosts.iter(), &previous, &[]).contains("a.com"));
        // まとめないサイト
        assert!(next_stacked(hosts.iter(), &HashSet::new(), &["b.com".to_owned()]).is_empty());
    }

    #[test]
    fn names_from_shared_title_part() {
        let titles: Vec<String> = [
            "Pull requests · ria/noctis - GitHub",
            "Issues · ria/noctis - GitHub",
            "GitHub",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        assert_eq!(stack_name(&titles, "github.com"), "GitHub");
        // 一部のタブだけに共通する部分は使わない
        let titles: Vec<String> = [
            "Pull requests · ria/noctis",
            "Pull requests · tricot/kaguya",
            "ria/noctis: ブラウザ",
            "tricot",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        assert_eq!(stack_name(&titles, "github.com"), "github.com");
        // すべてのタブに共通する部分は使う
        let titles: Vec<String> = ["記事 A | Example News", "記事 B | Example News"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        assert_eq!(stack_name(&titles, "news.example.jp"), "Example News");
        assert_eq!(
            stack_name(&["a".into(), "b".into()], "example.com"),
            "example.com"
        );
        assert_eq!(
            stripped_title("Issues · ria/noctis - GitHub", "GitHub"),
            "Issues · ria/noctis"
        );
        assert_eq!(stripped_title("GitHub", "GitHub"), "GitHub");
        assert_eq!(
            stripped_title("GitHub - ria/noctis: A web browser · GitHub", "GitHub"),
            "ria/noctis: A web browser"
        );
        assert_eq!(stripped_title("Qiita - 記事", "Qiita"), "記事");
    }
}
