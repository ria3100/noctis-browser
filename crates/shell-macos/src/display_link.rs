// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! CADisplayLink による vsync 通知。
//!
//! NSView から作る CADisplayLink は、ビューが表示されている画面のリフレッシュレート
//! （ProMotion の可変レートを含む）に自動で追従する。

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use noctis_engine::FrameClock;
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::NSView;
use objc2_foundation::{NSObject, NSObjectProtocol, NSRunLoop, NSRunLoopCommonModes};
use objc2_quartz_core::CADisplayLink;

/// 要求のない vsync がこの回数続いたら監視を止める（アイドル時の電力消費を抑える）。
const IDLE_FRAMES_BEFORE_PAUSE: u32 = 2;

type FrameCallback = Box<dyn Fn() + Send + 'static>;

#[derive(Default)]
struct State {
    pending: RefCell<Vec<FrameCallback>>,
    idle_frames: Cell<u32>,
    link: OnceCell<Retained<CADisplayLink>>,
    after_frame: OnceCell<Box<dyn Fn()>>,
}

impl State {
    fn fire(&self) {
        let callbacks = std::mem::take(&mut *self.pending.borrow_mut());
        if callbacks.is_empty() {
            let idle = self.idle_frames.get() + 1;
            self.idle_frames.set(idle);
            if idle >= IDLE_FRAMES_BEFORE_PAUSE
                && let Some(link) = self.link.get()
            {
                link.setPaused(true);
            }
            return;
        }

        self.idle_frames.set(0);
        for callback in callbacks {
            callback();
        }
        // 同じ vsync の中で描画まで進める
        if let Some(after_frame) = self.after_frame.get() {
            after_frame();
        }
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisDisplayLinkTarget"]
    #[ivars = Rc<State>]
    struct Target;

    unsafe impl NSObjectProtocol for Target {}

    impl Target {
        #[unsafe(method(onFrame:))]
        fn on_frame(&self, _link: &CADisplayLink) {
            self.ivars().fire();
        }
    }
);

pub struct DisplayLinkClock {
    state: Rc<State>,
    _target: Retained<Target>,
}

impl DisplayLinkClock {
    /// `view` はウィンドウに追加済みであること。
    /// `after_frame` は vsync でコールバックを呼んだ直後に呼ばれる（描画処理を想定）。
    pub fn new(view: &NSView, after_frame: impl Fn() + 'static) -> Rc<Self> {
        let mtm = view.mtm();
        let state = Rc::new(State::default());
        let _ = state.after_frame.set(Box::new(after_frame));

        let target = Target::alloc(mtm).set_ivars(state.clone());
        let target: Retained<Target> = unsafe { msg_send![super(target), init] };

        // SAFETY: target は onFrame: を実装している。
        let link = unsafe { view.displayLinkWithTarget_selector(&target, sel!(onFrame:)) };
        link.setPaused(true);
        // SAFETY: メインスレッドのメインランループに、共通モードで登録する
        // （ウィンドウのリサイズ中やスクロール追跡中も止まらないように）。
        unsafe { link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes) };
        let _ = state.link.set(link);

        Rc::new(Self {
            state,
            _target: target,
        })
    }
}

impl FrameClock for DisplayLinkClock {
    fn request_frame(&self, callback: FrameCallback) {
        self.state.pending.borrow_mut().push(callback);
        self.state.idle_frames.set(0);
        if let Some(link) = self.state.link.get()
            && link.isPaused()
        {
            link.setPaused(false);
        }
    }
}

impl Drop for DisplayLinkClock {
    fn drop(&mut self) {
        // CADisplayLink は target を保持しているため、明示的に止めて循環参照を切る
        if let Some(link) = self.state.link.get() {
            link.invalidate();
        }
    }
}
