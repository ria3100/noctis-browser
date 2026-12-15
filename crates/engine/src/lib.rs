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
    DevicePoint, EventLoopWaker, InputEvent, LoadStatus, MouseButtonAction, MouseButtonEvent,
    MouseMoveEvent, Opts, RefreshDriver, RenderingContext, Servo, ServoBuilder, WebView,
    WebViewBuilder, WebViewDelegate, WheelDelta, WheelEvent, WheelMode, WindowRenderingContext,
};

pub use dpi::PhysicalSize;
pub use raw_window_handle::{DisplayHandle, WindowHandle};
pub use url::Url;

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
        });

        let webview = WebViewBuilder::new(&servo, rendering_context.clone())
            .url(url)
            .hidpi_scale_factor(Scale::new(hidpi_scale))
            .delegate(delegate)
            .build();
        webview.focus();

        Ok(Self {
            servo,
            rendering_context,
            webview,
            needs_paint,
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
        } = self;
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

    /// `dx`/`dy` は macOS の scrollingDelta と同じ向き（正の dy で上方向へスクロール）。
    pub fn scroll(&self, point: Point, dx: f64, dy: f64, unit: ScrollUnit) {
        let (x, y, mode) = match unit {
            ScrollUnit::Pixel => (dx, dy, WheelMode::DeltaPixel),
            // servo 同梱の winit サンプルと同じ換算
            ScrollUnit::Line => (dx * LINE_HEIGHT, dy * LINE_HEIGHT, WheelMode::DeltaLine),
        };
        self.webview
            .notify_input_event(InputEvent::Wheel(WheelEvent::new(
                WheelDelta { x, y, z: 0.0, mode },
                device_point(point).into(),
            )));
    }

    pub fn set_hidpi_scale(&self, scale: f32) {
        self.webview.set_hidpi_scale_factor(Scale::new(scale));
    }
}

const LINE_HEIGHT: f64 = 76.0;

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

    fn notify_crashed(&self, _webview: WebView, reason: String, _backtrace: Option<String>) {
        warn!("webview crashed: {reason}");
    }
}
