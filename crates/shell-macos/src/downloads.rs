// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ダウンロード（WKDownload）の保存先の決定と、一覧のウィンドウ。
//!
//! ダウンロードはすべて ~/Downloads に保存する（同じ名前があれば「名前 2.拡張子」のように番号を付ける）。
//! アプリ全体で 1 つの DownloadManager が受け持つ。

use crate::cocoa::{TargetAction, button};
use std::cell::{Cell, OnceCell, RefCell};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSButton, NSColor, NSFont, NSImageView, NSLayoutAttribute, NSLineBreakMode,
    NSProgressIndicator, NSProgressIndicatorStyle, NSScrollView, NSStackView, NSTextField,
    NSUserInterfaceLayoutOrientation, NSView, NSWindow, NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{
    NSArray, NSByteCountFormatter, NSByteCountFormatterCountStyle, NSData,
    NSDistributedNotificationCenter, NSError, NSObject, NSObjectProtocol, NSProgress, NSSize,
    NSString, NSTimer, NSURL, NSURLResponse,
};
use objc2_web_kit::{WKDownload, WKDownloadDelegate};

const WINDOW_WIDTH: f64 = 440.0;
const WINDOW_HEIGHT: f64 = 320.0;
const ICON_SIZE: f64 = 32.0;
/// 進み具合の表示を更新する間隔（秒）
const REFRESH_INTERVAL: f64 = 0.5;

thread_local! {
    static MANAGER: OnceCell<Retained<DownloadManager>> = const { OnceCell::new() };
}

/// アプリ全体のダウンロードの管理役。
pub fn manager(mtm: MainThreadMarker) -> Retained<DownloadManager> {
    MANAGER.with(|cell| cell.get_or_init(|| DownloadManager::new(mtm)).clone())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    /// 保存先を決める前
    Starting,
    Running,
    Finished,
    Failed,
    Cancelled,
}

struct Item {
    id: u64,
    download: Retained<WKDownload>,
    /// 提案されたファイル名（保存先が決まるまでの表示用）
    name: String,
    destination: Option<PathBuf>,
    state: State,
    /// 終わった時刻（サイドバーのウィジェットに、しばらく出しておくため）
    finished_at: Option<std::time::Instant>,
    row: Row,
}

/// サイドバーのウィジェットに出す、ダウンロード 1 件の様子
pub(crate) struct DownloadSummary {
    pub(crate) name: String,
    /// 進み具合（0〜1。全体の大きさがわからなければ None）。終わっていれば None
    pub(crate) fraction: Option<f64>,
    /// 終わっていれば保存先
    pub(crate) finished: Option<PathBuf>,
}

/// 終わったダウンロードを、サイドバーのウィジェットに出しておく時間（秒）
const RECENT_FINISHED_SECONDS: u64 = 300;

/// 一覧の 1 行（アイコン・ファイル名・進み具合・状態・ボタン）
struct Row {
    view: Retained<NSStackView>,
    icon: Retained<NSImageView>,
    name: Retained<NSTextField>,
    progress: Retained<NSProgressIndicator>,
    status: Retained<NSTextField>,
    button: Retained<NSButton>,
}

#[derive(Default)]
pub struct Ivars {
    items: RefCell<Vec<Item>>,
    next_id: Cell<u64>,
    window: OnceCell<Retained<NSWindow>>,
    list: OnceCell<Retained<NSStackView>>,
    timer: RefCell<Option<Retained<NSTimer>>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisDownloadManager"]
    #[ivars = Ivars]
    pub struct DownloadManager;

    unsafe impl NSObjectProtocol for DownloadManager {}

    unsafe impl WKDownloadDelegate for DownloadManager {
        #[unsafe(method(download:decideDestinationUsingResponse:suggestedFilename:completionHandler:))]
        fn decide_destination(
            &self,
            download: &WKDownload,
            _response: &NSURLResponse,
            suggested_filename: &NSString,
            completion_handler: &block2::DynBlock<dyn Fn(*mut NSURL)>,
        ) {
            let destination = self.unique_destination(&suggested_filename.to_string());
            let url = NSURL::fileURLWithPath(&NSString::from_str(&destination.to_string_lossy()));
            self.item_mut(download, |item| {
                item.name = file_name(&destination);
                item.destination = Some(destination.clone());
                item.state = State::Running;
            });
            self.refresh_all();
            completion_handler.call((Retained::as_ptr(&url).cast_mut(),));
        }

        #[unsafe(method(downloadDidFinish:))]
        fn download_did_finish(&self, download: &WKDownload) {
            let destination = self
                .item_mut(download, |item| {
                    item.state = State::Finished;
                    item.finished_at = Some(std::time::Instant::now());
                    item.destination.clone()
                })
                .flatten();
            self.refresh_all();
            // Dock のダウンロードスタックを跳ねさせる（Safari と同じ通知）
            if let Some(path) = destination {
                // SAFETY: 通知名・オブジェクト（パスの文字列）・userInfo（なし）はどれも有効な値
                unsafe {
                    NSDistributedNotificationCenter::defaultCenter()
                        .postNotificationName_object_userInfo_deliverImmediately(
                            &NSString::from_str("com.apple.DownloadFileFinished"),
                            Some(&NSString::from_str(&path.to_string_lossy())),
                            None,
                            true,
                        );
                }
            }
        }

        #[unsafe(method(download:didFailWithError:resumeData:))]
        fn download_did_fail(
            &self,
            download: &WKDownload,
            _error: &NSError,
            _resume_data: Option<&NSData>,
        ) {
            let partial = self
                .item_mut(download, |item| {
                    if item.state != State::Cancelled {
                        item.state = State::Failed;
                    }
                    item.destination.clone()
                })
                .flatten();
            // 途中まで保存したファイルは残さない
            if let Some(path) = partial {
                let _ = std::fs::remove_file(path);
            }
            self.refresh_all();
        }
    }

    impl DownloadManager {
        /// 行のボタン（実行中は中止、完了後は Finder で表示）。tag が項目の ID
        #[unsafe(method(rowButtonPressed:))]
        fn row_button_pressed(&self, sender: &NSButton) {
            let Ok(id) = u64::try_from(sender.tag()) else {
                return;
            };
            let (download, state, destination) = {
                let items = self.ivars().items.borrow();
                let Some(item) = items.iter().find(|i| i.id == id) else {
                    return;
                };
                (item.download.clone(), item.state, item.destination.clone())
            };
            match state {
                State::Starting | State::Running => {
                    // 中止が済んでから、途中まで保存したファイルを消す
                    let partial = destination.clone();
                    let done = RcBlock::new(move |_resume_data: *mut NSData| {
                        if let Some(path) = &partial {
                            let _ = std::fs::remove_file(path);
                        }
                    });
                    // SAFETY: download は WebKit が渡した有効な WKDownload。完了ハンドラはメインスレッドで呼ばれる
                    unsafe { download.cancel(Some(&done)) };
                    self.item_mut(&download, |item| item.state = State::Cancelled);
                    self.refresh_all();
                }
                State::Finished => {
                    if let Some(path) = destination {
                        reveal_in_finder(&path);
                    }
                }
                State::Failed | State::Cancelled => {}
            }
        }

        /// 「消去」: 終わったダウンロードを一覧から外す（ファイルは消さない）
        #[unsafe(method(clearFinished:))]
        fn clear_finished(&self, _sender: Option<&AnyObject>) {
            let list = self.ivars().list.get().cloned();
            self.ivars().items.borrow_mut().retain(|item| {
                let keep = matches!(item.state, State::Starting | State::Running);
                if !keep && let Some(list) = &list {
                    list.removeArrangedSubview(&item.row.view);
                    item.row.view.removeFromSuperview();
                }
                keep
            });
        }
    }
);

impl DownloadManager {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars::default());
        // SAFETY: ivars を設定した直後の、まだ init していないオブジェクトを NSObject の init で初期化する
        unsafe { msg_send![super(this), init] }
    }

    /// ページの読み込みがダウンロードに変わった。保存先を決めて一覧に出す
    pub fn start(&self, download: &WKDownload) {
        // SAFETY: self は終了まで解放しない共有の DownloadManager なので、弱参照の delegate が先に消えることはない
        unsafe { download.setDelegate(Some(ProtocolObject::from_ref(self))) };
        // SAFETY: WKDownload の originalRequest は引数のない getter
        let name = unsafe { download.originalRequest() }
            .and_then(|r| r.URL())
            .and_then(|u| u.lastPathComponent())
            .map(|n| n.to_string())
            .filter(|n| !n.is_empty() && n != "/")
            .unwrap_or_else(|| "ダウンロード".to_owned());
        let id = self.ivars().next_id.get() + 1;
        self.ivars().next_id.set(id);
        let row = self.make_row(id);
        if let Some(list) = self.ivars().list.get() {
            // 新しいものを上に出す
            attach_row(list, &row, 0);
        }
        let item = Item {
            id,
            download: download.retain(),
            name,
            destination: None,
            state: State::Starting,
            finished_at: None,
            row,
        };
        Self::refresh_row(&item);
        self.ivars().items.borrow_mut().push(item);
        self.ensure_timer();
        self.show_window();
    }

    /// 進行中のダウンロードと、少し前に終わったダウンロード（新しいものから）
    pub(crate) fn summaries(&self) -> Vec<DownloadSummary> {
        let recent = std::time::Duration::from_secs(RECENT_FINISHED_SECONDS);
        self.ivars()
            .items
            .borrow()
            .iter()
            .rev()
            .filter_map(|item| match item.state {
                State::Starting | State::Running => {
                    // SAFETY: WKDownload は NSProgressReporting に準拠し、progress は NSProgress を返す
                    let progress: Retained<NSProgress> =
                        unsafe { msg_send![&*item.download, progress] };
                    let fraction =
                        (progress.totalUnitCount() > 0).then(|| progress.fractionCompleted());
                    Some(DownloadSummary {
                        name: item.name.clone(),
                        fraction,
                        finished: None,
                    })
                }
                State::Finished => item
                    .finished_at
                    .filter(|at| at.elapsed() < recent)
                    .and(item.destination.clone())
                    .map(|path| DownloadSummary {
                        name: item.name.clone(),
                        fraction: None,
                        finished: Some(path),
                    }),
                State::Failed | State::Cancelled => None,
            })
            .collect()
    }

    pub fn show_window(&self) {
        let window = self.ivars().window.get_or_init(|| self.make_window());
        window.makeKeyAndOrderFront(None);
    }

    /// download の項目を書き換える（見つからなければ None）
    fn item_mut<R>(&self, download: &WKDownload, f: impl FnOnce(&mut Item) -> R) -> Option<R> {
        let mut items = self.ivars().items.borrow_mut();
        let item = items
            .iter_mut()
            .find(|i| std::ptr::eq(&raw const *i.download, download))?;
        Some(f(item))
    }

    /// ~/Downloads の中で、既存のファイルや実行中のダウンロードと重ならない保存先
    fn unique_destination(&self, suggested: &str) -> PathBuf {
        let dir = PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_owned()))
            .join("Downloads");
        // パスの区切りなどを含む名前は使えないので置き換える
        let name: String = suggested
            .chars()
            .map(|c| {
                if c == '/' || c == ':' || c.is_control() {
                    '_'
                } else {
                    c
                }
            })
            .collect();
        let name = name.trim().trim_start_matches('.').to_owned();
        let name = if name.is_empty() {
            "ダウンロード".to_owned()
        } else {
            name
        };
        let (stem, extension) = match name.rfind('.') {
            Some(dot) if dot > 0 => (name[..dot].to_owned(), name[dot..].to_owned()),
            _ => (name.clone(), String::new()),
        };
        let reserved: Vec<PathBuf> = self
            .ivars()
            .items
            .borrow()
            .iter()
            .filter_map(|i| i.destination.clone())
            .collect();
        // 1 番目は元の名前、2 番目からは「名前 2.拡張子」のように番号を付ける
        for n in 1.. {
            let path = if n == 1 {
                dir.join(&name)
            } else {
                dir.join(format!("{stem} {n}{extension}"))
            };
            if !path.exists() && !reserved.contains(&path) {
                return path;
            }
        }
        unreachable!("使われていない名前はいずれ必ず見つかる")
    }

    /// 実行中のダウンロードがある間だけ、進み具合の表示を定期的に更新する
    fn ensure_timer(&self) {
        if self.ivars().timer.borrow().is_some() {
            return;
        }
        let block = RcBlock::new(|_timer: NonNull<NSTimer>| {
            let manager = manager(MainThreadMarker::new().expect("timer runs on the main thread"));
            manager.refresh_all();
        });
        // SAFETY: ブロックはメインスレッドのランループで呼ばれ、タイマーは ivars に入れて止めるまで持つ
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(REFRESH_INTERVAL, true, &block)
        };
        *self.ivars().timer.borrow_mut() = Some(timer);
    }

    fn refresh_all(&self) {
        let running = {
            let items = self.ivars().items.borrow();
            for item in items.iter() {
                Self::refresh_row(item);
            }
            items
                .iter()
                .any(|i| matches!(i.state, State::Starting | State::Running))
        };
        if !running && let Some(timer) = self.ivars().timer.borrow_mut().take() {
            timer.invalidate();
        }
    }

    fn refresh_row(item: &Item) {
        let row = &item.row;
        row.name.setStringValue(&NSString::from_str(&item.name));
        // SAFETY: WKDownload は NSProgressReporting に準拠し、progress は NSProgress を返す
        let progress: Retained<NSProgress> = unsafe { msg_send![&*item.download, progress] };
        let completed = progress.completedUnitCount();
        let total = progress.totalUnitCount();
        let (status, button_symbol, button_label) = match item.state {
            State::Starting | State::Running => {
                let text = if total > 0 {
                    format!("{} / {}", byte_count(completed), byte_count(total))
                } else {
                    byte_count(completed)
                };
                (text, "xmark.circle.fill", "中止")
            }
            State::Finished => (
                byte_count(completed.max(total)),
                "magnifyingglass.circle.fill",
                "Finder で表示",
            ),
            State::Failed => ("失敗しました".to_owned(), "", ""),
            State::Cancelled => ("中止しました".to_owned(), "", ""),
        };
        row.status.setStringValue(&NSString::from_str(&status));
        let running = matches!(item.state, State::Starting | State::Running);
        row.progress.setHidden(!running);
        if running {
            if total > 0 {
                row.progress.setIndeterminate(false);
                row.progress.setDoubleValue(progress.fractionCompleted());
            } else {
                row.progress.setIndeterminate(true);
                // SAFETY: 不確定表示の NSProgressIndicator のアニメーションを始めるだけ（引数は sender で None でよい）
                unsafe { row.progress.startAnimation(None) };
            }
        }
        row.button.setHidden(button_symbol.is_empty());
        if !button_symbol.is_empty() {
            row.button
                .setImage(crate::ui::symbol_image(button_symbol, button_label).as_deref());
            row.button
                .setToolTip(Some(&NSString::from_str(button_label)));
        }
        let space = NSWorkspace::sharedWorkspace();
        let icon = if let (Some(path), State::Finished) = (&item.destination, item.state) {
            space.iconForFile(&NSString::from_str(&path.to_string_lossy()))
        } else {
            let extension = Path::new(&item.name)
                .extension()
                .map_or_default(|e| e.to_string_lossy().into_owned());
            #[expect(
                deprecated,
                reason = "置き換えの iconForContentType は UTType が必要になるため"
            )]
            space.iconForFileType(&NSString::from_str(&extension))
        };
        row.icon.setImage(Some(&icon));
    }

    fn make_row(&self, id: u64) -> Row {
        let mtm = self.mtm();
        let icon = NSImageView::new(mtm);
        icon.widthAnchor()
            .constraintEqualToConstant(ICON_SIZE)
            .setActive(true);
        icon.heightAnchor()
            .constraintEqualToConstant(ICON_SIZE)
            .setActive(true);

        let name = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        name.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
        name.setFont(Some(&NSFont::systemFontOfSize(NSFont::systemFontSize())));
        name.setContentCompressionResistancePriority_forOrientation(
            1.0,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );

        let progress = NSProgressIndicator::new(mtm);
        progress.setStyle(NSProgressIndicatorStyle::Bar);
        progress.setControlSize(objc2_app_kit::NSControlSize::Small);
        progress.setMinValue(0.0);
        progress.setMaxValue(1.0);

        let status = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        status.setFont(Some(&NSFont::systemFontOfSize(
            NSFont::smallSystemFontSize(),
        )));
        status.setTextColor(Some(&NSColor::secondaryLabelColor()));

        let texts = NSStackView::stackViewWithViews(
            &NSArray::from_retained_slice(&[
                Retained::into_super(Retained::into_super(name.clone())),
                Retained::into_super(progress.clone()),
                Retained::into_super(Retained::into_super(status.clone())),
            ]),
            mtm,
        );
        texts.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        texts.setAlignment(NSLayoutAttribute::Leading);
        texts.setSpacing(2.0);
        // ファイル名の欄を広げ、ボタンを右端に寄せる
        texts.setContentHuggingPriority_forOrientation(
            1.0,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        progress
            .widthAnchor()
            .constraintEqualToAnchor(&texts.widthAnchor())
            .setActive(true);

        let button = NSButton::new(mtm);
        button.setBordered(false);
        button.setTag(isize::try_from(id).expect("ダウンロードの ID は isize に収まる"));
        button.set_target_action(self, sel!(rowButtonPressed:));

        let view = NSStackView::stackViewWithViews(
            &NSArray::from_retained_slice(&[
                Retained::into_super(Retained::into_super(icon.clone())),
                Retained::into_super(texts),
                Retained::into_super(Retained::into_super(button.clone())),
            ]),
            mtm,
        );
        view.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        // 既定（gravity areas）では中身が伸びないので、ファイル名の欄を伸ばす Fill にする
        view.setDistribution(objc2_app_kit::NSStackViewDistribution::Fill);
        view.setAlignment(NSLayoutAttribute::CenterY);
        view.setSpacing(10.0);
        view.setEdgeInsets(objc2_foundation::NSEdgeInsets {
            top: 6.0,
            left: 12.0,
            bottom: 6.0,
            right: 12.0,
        });
        Row {
            view,
            icon,
            name,
            progress,
            status,
            button,
        }
    }

    fn make_window(&self) -> Retained<NSWindow> {
        let mtm = self.mtm();
        let window = crate::ui::make_panel_window(
            mtm,
            NSSize::new(WINDOW_WIDTH, WINDOW_HEIGHT),
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Resizable,
            "ダウンロード",
        );
        window.setFrameAutosaveName(&NSString::from_str("noctis.downloads"));
        window.center();

        let list = NSStackView::new(mtm);
        list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        list.setAlignment(NSLayoutAttribute::Leading);
        list.setSpacing(0.0);
        list.setTranslatesAutoresizingMaskIntoConstraints(false);
        // 既にある項目（ウィンドウを閉じていた間に始まったもの）を新しい順に並べる
        for (index, item) in self.ivars().items.borrow().iter().rev().enumerate() {
            attach_row(&list, &item.row, index.cast_signed());
        }

        let document: Retained<crate::ui::FlippedView> =
            // SAFETY: FlippedView は NSView の子クラスで、init で使える状態になる
            unsafe { msg_send![crate::ui::FlippedView::alloc(mtm), init] };
        document.setTranslatesAutoresizingMaskIntoConstraints(false);
        document.addSubview(&list);
        let scroll = NSScrollView::new(mtm);
        scroll.setHasVerticalScroller(true);
        scroll.setDrawsBackground(false);
        scroll.setDocumentView(Some(&document));
        scroll.setTranslatesAutoresizingMaskIntoConstraints(false);
        let clip = scroll.contentView();
        document
            .leadingAnchor()
            .constraintEqualToAnchor(&clip.leadingAnchor())
            .setActive(true);
        document
            .trailingAnchor()
            .constraintEqualToAnchor(&clip.trailingAnchor())
            .setActive(true);
        document
            .topAnchor()
            .constraintEqualToAnchor(&clip.topAnchor())
            .setActive(true);
        for (a, b) in [
            (list.leadingAnchor(), document.leadingAnchor()),
            (list.trailingAnchor(), document.trailingAnchor()),
        ] {
            a.constraintEqualToAnchor(&b).setActive(true);
        }
        list.topAnchor()
            .constraintEqualToAnchor(&document.topAnchor())
            .setActive(true);
        list.bottomAnchor()
            .constraintEqualToAnchor(&document.bottomAnchor())
            .setActive(true);

        let clear = button(mtm, "消去", self, sel!(clearFinished:));
        clear.setToolTip(Some(&NSString::from_str(
            "終わったダウンロードを一覧から消します（ファイルは残ります）",
        )));
        clear.setTranslatesAutoresizingMaskIntoConstraints(false);

        let content: Retained<NSView> = window.contentView().expect("window has a content view");
        content.addSubview(&scroll);
        content.addSubview(&clear);
        scroll
            .topAnchor()
            .constraintEqualToAnchor(&content.topAnchor())
            .setActive(true);
        scroll
            .leadingAnchor()
            .constraintEqualToAnchor(&content.leadingAnchor())
            .setActive(true);
        scroll
            .trailingAnchor()
            .constraintEqualToAnchor(&content.trailingAnchor())
            .setActive(true);
        clear
            .topAnchor()
            .constraintEqualToAnchor_constant(&scroll.bottomAnchor(), 8.0)
            .setActive(true);
        clear
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&content.trailingAnchor(), -12.0)
            .setActive(true);
        clear
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&content.bottomAnchor(), -10.0)
            .setActive(true);

        let _ = self.ivars().list.set(list);
        window
    }
}

/// 一覧の index の位置に行を入れ、幅を一覧に合わせる
fn attach_row(list: &NSStackView, row: &Row, index: isize) {
    list.insertArrangedSubview_atIndex(&row.view, index);
    row.view
        .widthAnchor()
        .constraintEqualToAnchor(&list.widthAnchor())
        .setActive(true);
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned())
}

fn byte_count(bytes: i64) -> String {
    NSByteCountFormatter::stringFromByteCount_countStyle(
        bytes.max(0),
        NSByteCountFormatterCountStyle::File,
    )
    .to_string()
}

fn reveal_in_finder(path: &Path) {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    NSWorkspace::sharedWorkspace()
        .activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&[url]));
}
