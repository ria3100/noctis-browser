// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Servo 呼び出しの集約層。
//!
//! Servo の API はリリースごとに変わるため、Servo の型はこのクレートの外へ出さない。
//! UI 層は [`Browser`]・[`Waker`]・[`FrameClock`]・[`BrowserEvents`] と入力用の型だけを使う。

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Once};

use euclid::Scale;
use log::{info, warn};
use servo::{
    AllowOrDenyRequest, AuthenticationRequest, CompositionEvent, CompositionState, Cursor,
    DeviceIntRect, DevicePoint, EditingActionEvent, EmbedderControl, EmbedderControlId,
    EventLoopWaker, ImeEvent, InputEvent, KeyState, KeyboardEvent, LoadStatus, MouseButtonAction,
    MouseButtonEvent, MouseLeftViewportEvent, MouseMoveEvent, Opts, PermissionRequest,
    RefreshDriver, RenderingContext, Servo, ServoBuilder, WebView, WebViewBuilder, WebViewDelegate,
    WheelDelta, WheelEvent, WheelMode, WindowRenderingContext,
};

mod prompt;

pub use dpi::PhysicalSize;
pub use prompt::{MenuEntry, Prompt, PromptId, PromptResponse, SelectEntry};
pub use raw_window_handle::{DisplayHandle, WindowHandle};
pub use url::Url;

/// キーボード入力の型。W3C UI Events に対応する keyboard-types の型をそのまま使う
/// （Servo 固有の型ではなく、Servo の更新で変わりにくいため engine の外へ出してよいとする）。
pub mod keyboard {
    pub use servo::{Code, Key, Location, Modifiers, NamedKey};
}

/// キー入力 1 回分。
#[derive(Clone, Debug)]
pub struct KeyInput {
    pub pressed: bool,
    pub key: keyboard::Key,
    pub code: keyboard::Code,
    pub location: keyboard::Location,
    pub modifiers: keyboard::Modifiers,
    pub repeat: bool,
}

/// 編集メニューから送る操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditAction {
    Copy,
    Cut,
    Paste,
}

/// Servo が別スレッドからイベントループを起こすための口。
/// 実装側は UI のメインスレッドで [`Browser::pump`] を呼ぶ。
pub trait Waker: Send + Sync + 'static {
    fn wake(&self);
}

/// 画面のリフレッシュ（vsync）を通知する口。
///
/// Servo は次のフレームを描きたいときに [`FrameClock::request_frame`] を呼ぶ。
/// 実装側は次の vsync で、それまでに登録されたコールバックをすべて呼ぶ。
/// 登録がない間は vsync の監視を止めてよい。
pub trait FrameClock {
    fn request_frame(&self, callback: Box<dyn Fn() + Send + 'static>);
}

/// ページ側の状態変化を UI 層へ伝える。すべてメインスレッドから呼ばれる。
pub trait BrowserEvents {
    fn url_changed(&self, _url: &Url) {}
    fn title_changed(&self, _title: Option<&str>) {}
    fn loading_changed(&self, _loading: bool) {}
    fn cursor_changed(&self, _cursor: CursorKind) {}
    /// ページからの要求を表示する。表示後、[`Browser::respond`] で応答すること。
    /// Servo の処理中に呼ばれるため、モーダルなど入れ子のランループを回す UI はここで直接開かず、
    /// 処理が戻ってから開くこと。
    fn show_prompt(&self, _id: PromptId, _prompt: Prompt) {}
    /// ページ側の都合で要求が取り消された。表示中なら閉じる。
    fn hide_prompt(&self, _id: PromptId) {}
    /// 編集可能な要素にフォーカスが移った（`Some`、要素の位置）／外れた（`None`）。
    /// IME を有効にするかどうかの判断に使う。
    fn input_method_changed(&self, _area: Option<Rect>) {}
}

/// IME の変換状態の変化。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImeComposition {
    Start,
    /// 変換中の文字列
    Update(String),
    /// 確定した文字列
    End(String),
}

/// ページが要求するマウスカーソルの形。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorKind {
    Hidden,
    #[default]
    Default,
    Pointer,
    Text,
    VerticalText,
    Crosshair,
    Move,
    Grab,
    Grabbing,
    NotAllowed,
    ContextMenu,
    Copy,
    Alias,
    Help,
    Wait,
    Progress,
    Cell,
    ZoomIn,
    ZoomOut,
    ResizeLeftRight,
    ResizeUpDown,
    ResizeLeft,
    ResizeRight,
    ResizeUp,
    ResizeDown,
    ResizeNeSw,
    ResizeNwSe,
    ResizeNe,
    ResizeNw,
    ResizeSe,
    ResizeSw,
    ResizeColumn,
    ResizeRow,
}

impl From<Cursor> for CursorKind {
    fn from(cursor: Cursor) -> Self {
        match cursor {
            Cursor::None => Self::Hidden,
            Cursor::Default => Self::Default,
            Cursor::Pointer => Self::Pointer,
            Cursor::ContextMenu => Self::ContextMenu,
            Cursor::Help => Self::Help,
            Cursor::Progress => Self::Progress,
            Cursor::Wait => Self::Wait,
            Cursor::Cell => Self::Cell,
            Cursor::Crosshair => Self::Crosshair,
            Cursor::Text => Self::Text,
            Cursor::VerticalText => Self::VerticalText,
            Cursor::Alias => Self::Alias,
            Cursor::Copy => Self::Copy,
            Cursor::Move | Cursor::AllScroll => Self::Move,
            Cursor::NoDrop | Cursor::NotAllowed => Self::NotAllowed,
            Cursor::Grab => Self::Grab,
            Cursor::Grabbing => Self::Grabbing,
            Cursor::EResize => Self::ResizeRight,
            Cursor::WResize => Self::ResizeLeft,
            Cursor::NResize => Self::ResizeUp,
            Cursor::SResize => Self::ResizeDown,
            Cursor::NeResize => Self::ResizeNe,
            Cursor::NwResize => Self::ResizeNw,
            Cursor::SeResize => Self::ResizeSe,
            Cursor::SwResize => Self::ResizeSw,
            Cursor::EwResize => Self::ResizeLeftRight,
            Cursor::NsResize => Self::ResizeUpDown,
            Cursor::NeswResize => Self::ResizeNeSw,
            Cursor::NwseResize => Self::ResizeNwSe,
            Cursor::ColResize => Self::ResizeColumn,
            Cursor::RowResize => Self::ResizeRow,
            Cursor::ZoomIn => Self::ZoomIn,
            Cursor::ZoomOut => Self::ZoomOut,
        }
    }
}

/// マウスボタン。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Primary,
    Secondary,
    Auxiliary,
    Back,
    Forward,
    Other(u16),
}

/// スクロール量の単位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollUnit {
    /// トラックパッドなど、ピクセル単位の精密なスクロール（デバイスピクセル）
    Pixel,
    /// ホイールマウスなど、行単位のスクロール
    Line,
}

/// 描画先の左上を原点とする矩形（デバイスピクセル）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl From<DeviceIntRect> for Rect {
    fn from(rect: DeviceIntRect) -> Self {
        Self {
            x: rect.min.x as f32,
            y: rect.min.y as f32,
            width: rect.width() as f32,
            height: rect.height() as f32,
        }
    }
}

/// 座標はすべて描画先の左上を原点とするデバイスピクセル。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug)]
pub enum Error {
    RenderingContext(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::RenderingContext(e) => write!(f, "failed to create rendering context: {e}"),
        }
    }
}

impl std::error::Error for Error {}

/// [`Browser::new`] に渡す設定。
pub struct BrowserConfig {
    /// 描画先のサイズ（デバイスピクセル）
    pub size: PhysicalSize<u32>,
    /// デバイスピクセル / 論理ピクセル（Retina では 2.0）
    pub hidpi_scale: f32,
    pub waker: Arc<dyn Waker>,
    /// `None` の場合は Servo 内蔵のタイマー（固定間隔）で描画する
    pub frame_clock: Option<Rc<dyn FrameClock>>,
    pub events: Rc<dyn BrowserEvents>,
    pub url: Url,
    /// Cookie・キャッシュ・ストレージの保存先。`None` なら終了時に破棄する一時プロファイル。
    pub data_dir: Option<PathBuf>,
}

/// 1 つの描画先（NSView など）に 1 つの WebView を表示するブラウザ。
pub struct Browser {
    servo: Servo,
    rendering_context: Rc<WindowRenderingContext>,
    webview: WebView,
    needs_paint: Rc<Cell<bool>>,
    delegate: Rc<Delegate>,
}

impl Browser {
    /// `window_handle` が指す描画先に Servo を描画する。メインスレッドで呼ぶこと。
    pub fn new(
        display_handle: DisplayHandle<'_>,
        window_handle: WindowHandle<'_>,
        config: BrowserConfig,
    ) -> Result<Self, Error> {
        let BrowserConfig {
            size,
            hidpi_scale,
            waker,
            frame_clock,
            events,
            url,
            data_dir,
        } = config;
        install_crypto_provider();

        if let Some(dir) = &data_dir
            && let Err(e) = std::fs::create_dir_all(dir)
        {
            warn!("failed to create data directory {}: {e}", dir.display());
        }
        let opts = Opts {
            // 既定の true だと、1 つのページのスクリプトスレッドが落ちただけでプロセスごと終了する
            hard_fail: false,
            temporary_storage: data_dir.is_none(),
            config_dir: data_dir,
            ..Default::default()
        };

        let rendering_context = match frame_clock {
            Some(clock) => WindowRenderingContext::new_with_refresh_driver(
                display_handle,
                window_handle,
                size,
                Rc::new(FrameClockAdapter(clock)),
            ),
            None => WindowRenderingContext::new(display_handle, window_handle, size),
        };
        let rendering_context =
            Rc::new(rendering_context.map_err(|e| Error::RenderingContext(format!("{e:?}")))?);
        rendering_context
            .make_current()
            .map_err(|e| Error::RenderingContext(format!("{e:?}")))?;

        let servo = ServoBuilder::default()
            .opts(opts)
            .event_loop_waker(Box::new(WakerAdapter(waker)))
            .build();
        servo.setup_logging();

        let needs_paint = Rc::new(Cell::new(false));
        let delegate = Rc::new(Delegate {
            events,
            needs_paint: needs_paint.clone(),
            prompts: Default::default(),
            input_method: Cell::new(None),
        });

        let webview = WebViewBuilder::new(&servo, rendering_context.clone())
            .url(url)
            .hidpi_scale_factor(Scale::new(hidpi_scale))
            .delegate(delegate.clone())
            .build();
        webview.focus();

        Ok(Self {
            servo,
            rendering_context,
            webview,
            needs_paint,
            delegate,
        })
    }

    /// Servo を終了する。Cookie などの書き出しが終わるまで戻らない。
    ///
    /// 終了処理は Servo の Drop で行われるため、アプリ終了時に必ず呼ぶ（drop する）こと。
    pub fn shutdown(self) {
        let Self {
            servo,
            rendering_context,
            webview,
            needs_paint: _,
            delegate,
        } = self;
        // 応答待ちの要求を先に破棄する（Servo の既定動作で応答される）
        drop(delegate);
        info!("shutting down servo");
        drop(webview);
        drop(servo);
        drop(rendering_context);
        info!("servo shut down");
    }

    /// Servo のイベントを処理し、新しいフレームがあれば描画する。
    pub fn pump(&self) {
        self.servo.spin_event_loop();
        if self.needs_paint.replace(false) {
            self.webview.paint();
            self.rendering_context.present();
        }
    }

    pub fn load(&self, url: Url) {
        self.webview.load(url);
        self.pump();
    }

    pub fn reload(&self) {
        self.webview.reload();
    }

    pub fn go_back(&self) {
        if self.webview.can_go_back() {
            self.webview.go_back(1);
        }
    }

    pub fn go_forward(&self) {
        if self.webview.can_go_forward() {
            self.webview.go_forward(1);
        }
    }

    pub fn resize(&self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 || size == self.rendering_context.size() {
            return;
        }
        self.webview.resize(size);
        self.needs_paint.set(true);
        self.pump();
    }

    pub fn mouse_move(&self, point: Point) {
        self.webview
            .notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(
                device_point(point).into(),
            )));
    }

    pub fn mouse_button(&self, point: Point, button: MouseButton, pressed: bool) {
        let action = if pressed {
            MouseButtonAction::Down
        } else {
            MouseButtonAction::Up
        };
        let button = match button {
            MouseButton::Primary => servo::MouseButton::Primary,
            MouseButton::Secondary => servo::MouseButton::Secondary,
            MouseButton::Auxiliary => servo::MouseButton::Auxiliary,
            MouseButton::Back => servo::MouseButton::Back,
            MouseButton::Forward => servo::MouseButton::Forward,
            MouseButton::Other(n) => servo::MouseButton::Other(n),
        };
        self.webview
            .notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
                action,
                button,
                device_point(point).into(),
            )));
    }

    /// [`BrowserEvents::show_prompt`] で表示した要求に応答する。
    pub fn respond(&self, id: PromptId, response: PromptResponse) {
        self.delegate.prompts.respond(id, response);
    }

    pub fn key(&self, input: KeyInput) {
        let state = if input.pressed {
            KeyState::Down
        } else {
            KeyState::Up
        };
        self.webview
            .notify_input_event(InputEvent::Keyboard(KeyboardEvent::new_without_event(
                state,
                input.key,
                input.code,
                input.location,
                input.modifiers,
                input.repeat,
                false,
            )));
    }

    pub fn ime(&self, composition: ImeComposition) {
        let (state, data) = match composition {
            ImeComposition::Start => (CompositionState::Start, String::new()),
            ImeComposition::Update(text) => (CompositionState::Update, text),
            ImeComposition::End(text) => (CompositionState::End, text),
        };
        self.webview
            .notify_input_event(InputEvent::Ime(ImeEvent::Composition(CompositionEvent {
                state,
                data,
            })));
    }

    /// 利用者が IME の変換を取り消した。
    pub fn ime_dismissed(&self) {
        self.webview
            .notify_input_event(InputEvent::Ime(ImeEvent::Dismissed));
    }

    pub fn edit(&self, action: EditAction) {
        let action = match action {
            EditAction::Copy => EditingActionEvent::Copy,
            EditAction::Cut => EditingActionEvent::Cut,
            EditAction::Paste => EditingActionEvent::Paste,
        };
        self.webview
            .notify_input_event(InputEvent::EditingAction(action));
    }

    /// ページにキーボードフォーカスがあるか（アドレスバー編集中などは false）。
    pub fn set_focused(&self, focused: bool) {
        if focused {
            self.webview.focus();
        } else {
            self.webview.blur();
        }
    }

    /// マウスカーソルが描画領域の外に出た。
    pub fn mouse_left(&self) {
        self.webview
            .notify_input_event(InputEvent::MouseLeftViewport(MouseLeftViewportEvent {
                focus_moving_to_another_iframe: false,
            }));
    }

    /// `dx`/`dy` は macOS の scrollingDelta と同じ向き（正の dy で上方向へスクロール）。
    pub fn scroll(&self, point: Point, dx: f64, dy: f64, unit: ScrollUnit) {
        // Servo は mode に関係なく値をピクセルとしてスクロールするため、常にピクセルで送る
        // （DeltaLine で送ると JS の WheelEvent.deltaMode と値の単位が食い違う）
        let (x, y) = match unit {
            ScrollUnit::Pixel => (dx, dy),
            ScrollUnit::Line => (dx * LINE_HEIGHT, dy * LINE_HEIGHT),
        };
        self.webview
            .notify_input_event(InputEvent::Wheel(WheelEvent::new(
                WheelDelta {
                    x,
                    y,
                    z: 0.0,
                    mode: WheelMode::DeltaPixel,
                },
                device_point(point).into(),
            )));
    }

    /// ピンチ操作。`magnification` は macOS の NSEvent.magnification と同じ（0.0 で変化なし）。
    pub fn pinch_zoom(&self, point: Point, magnification: f32) {
        self.webview
            .adjust_pinch_zoom(1.0 + magnification, device_point(point));
    }

    /// スマートズーム（2 本指ダブルタップ）。等倍と 2 倍を切り替える。
    pub fn toggle_smart_zoom(&self, point: Point) {
        let current = self.webview.pinch_zoom();
        let factor = if current > 1.0 {
            1.0 / current
        } else {
            SMART_ZOOM_SCALE
        };
        self.webview.adjust_pinch_zoom(factor, device_point(point));
    }

    pub fn set_hidpi_scale(&self, scale: f32) {
        self.webview.set_hidpi_scale_factor(Scale::new(scale));
    }
}

/// 行単位のスクロール 1 行あたりのピクセル数（servo 同梱の winit サンプルと同じ値）
const LINE_HEIGHT: f64 = 76.0;
const SMART_ZOOM_SCALE: f32 = 2.0;

fn device_point(point: Point) -> DevicePoint {
    DevicePoint::new(point.x, point.y)
}

fn install_crypto_provider() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // 既に別の箇所で設定済みなら何もしない
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    });
}

struct FrameClockAdapter(Rc<dyn FrameClock>);

impl RefreshDriver for FrameClockAdapter {
    fn observe_next_frame(&self, start_frame_callback: Box<dyn Fn() + Send + 'static>) {
        self.0.request_frame(start_frame_callback);
    }
}

struct WakerAdapter(Arc<dyn Waker>);

impl EventLoopWaker for WakerAdapter {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(WakerAdapter(self.0.clone()))
    }

    fn wake(&self) {
        self.0.wake();
    }
}

struct Delegate {
    events: Rc<dyn BrowserEvents>,
    needs_paint: Rc<Cell<bool>>,
    prompts: prompt::Prompts,
    /// 表示中の IME 要求
    input_method: Cell<Option<EmbedderControlId>>,
}

impl WebViewDelegate for Delegate {
    fn notify_new_frame_ready(&self, _webview: WebView) {
        self.needs_paint.set(true);
    }

    fn notify_url_changed(&self, _webview: WebView, url: Url) {
        self.events.url_changed(&url);
    }

    fn notify_page_title_changed(&self, _webview: WebView, title: Option<String>) {
        self.events.title_changed(title.as_deref());
    }

    fn notify_load_status_changed(&self, _webview: WebView, status: LoadStatus) {
        self.events.loading_changed(status != LoadStatus::Complete);
    }

    fn show_embedder_control(&self, _webview: WebView, control: EmbedderControl) {
        if let EmbedderControl::InputMethod(input_method) = &control {
            self.input_method.set(Some(input_method.id()));
            self.events
                .input_method_changed(Some(Rect::from(input_method.position())));
            return;
        }
        if let Some((id, prompt)) = self.prompts.add_control(control) {
            self.events.show_prompt(id, prompt);
        }
    }

    fn hide_embedder_control(&self, _webview: WebView, control_id: EmbedderControlId) {
        if self.input_method.get() == Some(control_id) {
            self.input_method.set(None);
            self.events.input_method_changed(None);
            return;
        }
        if let Some(id) = self.prompts.remove_control(control_id) {
            self.events.hide_prompt(id);
        }
    }

    fn request_authentication(&self, _webview: WebView, request: AuthenticationRequest) {
        let (id, prompt) = self.prompts.add_authentication(request);
        self.events.show_prompt(id, prompt);
    }

    fn request_permission(&self, _webview: WebView, request: PermissionRequest) {
        let (id, prompt) = self.prompts.add_permission(request);
        self.events.show_prompt(id, prompt);
    }

    fn request_unload(&self, _webview: WebView, request: AllowOrDenyRequest) {
        let (id, prompt) = self.prompts.add_unload(request);
        self.events.show_prompt(id, prompt);
    }

    fn notify_cursor_changed(&self, _webview: WebView, cursor: Cursor) {
        self.events.cursor_changed(cursor.into());
    }

    fn notify_crashed(&self, _webview: WebView, reason: String, _backtrace: Option<String>) {
        warn!("webview crashed: {reason}");
    }
}
