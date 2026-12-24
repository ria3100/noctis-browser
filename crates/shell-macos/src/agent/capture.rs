// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! page_screenshot (visible area, element, region or whole page), upload_image and gif_creator.
//!
//! The last screenshot of each session is kept as PNG so upload_image can put it into a page.
//! gif_creator captures the tab a few times a second while recording and writes an animated GIF.
//! While an agent's capture is taken, the text of card number, security code and one-time code
//! fields is shown as dots, in every frame.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use block2::RcBlock;
use noctis_agent::mcp::Content;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AllocAnyThread, MainThreadMarker, Message};
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSColor, NSDeviceRGBColorSpace, NSGraphicsContext,
    NSImage, NSImageCompressionFactor, NSImageInterpolation, NSPDFImageRep, NSRectFill,
};
use objc2_foundation::{
    NSData, NSDataBase64EncodingOptions, NSDictionary, NSError, NSNumber, NSPoint, NSRect, NSSize,
};
use objc2_web_kit::{WKFrameInfo, WKSnapshotConfiguration, WKWebView};
use serde_json::{Value, json};

use super::SessionId;
use super::exec::{Call, decode, run_page_function, settle, text_argument};
use crate::cocoa::WebViewExt;
use crate::scripts::{ActionDone, PageCall, PagePoint, Rect, UploadFile};

/// Longest side of a returned image, in pixels, unless full_resolution is set.
const RETURN_WIDTH: f64 = 1280.0;

/// Agents reject taller images.
const MAX_RETURN_SIDE: f64 = 7900.0;

/// JPEG quality, 0 to 1.
const JPEG_QUALITY: f64 = 0.7;

/// Limits for whole-page captures, in pixels.
const MAX_PAGE_PIXELS: f64 = 40_000_000.0;
const MAX_PAGE_HEIGHT: f64 = 32_000.0;

const SCREENSHOT_FOLDER: &str = "screenshots";
const GIF_FOLDER: &str = "gif";

/// GIF frame width in pixels.
const GIF_WIDTH: f64 = 800.0;

/// Seconds between GIF frames.
const GIF_INTERVAL: f64 = 0.25;

const MAX_GIF_FRAMES: usize = 600;

/// gif crate quantization speed (1 best to 30 fastest).
const GIF_SPEED: i32 = 10;
const SCREENSHOT_NAME: &str = "screenshot.png";
/// Most characters of a screenshot's page title and address in the upload confirmation.
const SHOWN_TITLE_CHARS: usize = 80;
const SHOWN_URL_CHARS: usize = 200;

struct GifFrame {
    width: u16,
    height: u16,
    rgba: Vec<u8>,
    /// Hundredths of a second.
    delay: u16,
}

struct GifRecording {
    /// Distinguishes recordings, so the capture chain of a replaced one stops.
    generation: u64,
    web_view: Retained<WKWebView>,
    recording: bool,
    frames: Vec<GifFrame>,
}

/// A screenshot as PNG, with the page it shows.
#[derive(Clone)]
struct Screenshot {
    png: Vec<u8>,
    source: PageSource,
}

/// The title and address of a captured page.
#[derive(Clone)]
struct PageSource {
    title: String,
    url: String,
}

impl PageSource {
    fn of(web_view: &WKWebView) -> Self {
        Self {
            title: web_view
                .page_title()
                .map_or_else(String::new, |t| t.to_string()),
            url: crate::page_url::committed(web_view).unwrap_or_default(),
        }
    }
}

thread_local! {
    /// Each session's last screenshot.
    static LAST: RefCell<HashMap<SessionId, Screenshot>> = RefCell::new(HashMap::new());
    static GIFS: RefCell<HashMap<SessionId, GifRecording>> = RefCell::new(HashMap::new());
    /// Calls waiting for a GIF being encoded on another thread.
    static EXPORTS: RefCell<HashMap<u64, Call>> = RefCell::new(HashMap::new());
    static NEXT_EXPORT: Cell<u64> = const { Cell::new(0) };
    static NEXT_GIF: Cell<u64> = const { Cell::new(0) };
}

pub(super) fn release(session: SessionId) {
    LAST.with(|last| last.borrow_mut().remove(&session));
    GIFS.with(|gifs| gifs.borrow_mut().remove(&session));
}

/// Stops the session's recording, keeping its frames for export.
pub(super) fn stop_recording(session: SessionId) {
    GIFS.with(|gifs| {
        if let Some(gif) = gifs.borrow_mut().get_mut(&session) {
            gif.recording = false;
        }
    });
}

/// Stops every recording of the tab `key`, whichever session started it.
pub(super) fn stop_recording_tab(key: u64) {
    let controllers = crate::window::all_controllers();
    GIFS.with(|gifs| {
        for gif in gifs.borrow_mut().values_mut() {
            let tab = controllers.iter().find_map(|c| c.tab_of(&gif.web_view));
            if tab.is_some_and(|tab| tab.raw() == key) {
                gif.recording = false;
            }
        }
    });
}

/// gif_creator.
pub(super) fn gif(call: Call, web_view: &WKWebView) {
    let session = call.session;
    let action = call.arguments["action"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    match action.as_str() {
        "start_recording" => {
            let generation = NEXT_GIF.with(|next| {
                next.set(next.get() + 1);
                next.get()
            });
            let restarted = GIFS.with(|gifs| {
                gifs.borrow_mut()
                    .insert(
                        session,
                        GifRecording {
                            generation,
                            web_view: web_view.retain(),
                            recording: true,
                            frames: Vec::new(),
                        },
                    )
                    .is_some()
            });
            capture_frame(session, generation);
            call.text(&json!({
                "recording": true,
                "message": if restarted { "Started a new recording; earlier frames were discarded." } else { "Recording the tab. Do the steps, then call stop_recording and export." },
            }));
        }
        "stop_recording" => {
            let frames = GIFS.with(|gifs| {
                gifs.borrow_mut().get_mut(&session).map(|gif| {
                    gif.recording = false;
                    gif.frames.len()
                })
            });
            match frames {
                Some(frames) => call.text(&json!({ "recording": false, "frames": frames })),
                None => call.finish(Err("not recording; call start_recording first".into())),
            }
        }
        "clear" => {
            GIFS.with(|gifs| gifs.borrow_mut().remove(&session));
            call.text(&json!({ "cleared": true }));
        }
        "export" => export(call),
        other => call.finish(Err(format!(
            "unknown action {other}; use start_recording, stop_recording, export or clear"
        ))),
    }
}

/// Captures one frame, then schedules the next while recording.
fn capture_frame(session: SessionId, generation: u64) {
    let web_view = GIFS.with(|gifs| {
        gifs.borrow()
            .get(&session)
            .filter(|gif| {
                gif.generation == generation && gif.recording && gif.frames.len() < MAX_GIF_FRAMES
            })
            .map(|gif| gif.web_view.clone())
    });
    let Some(web_view) = web_view else { return };
    // Stops once the tab closes or moves out of the session's space.
    let tab_space = crate::window::all_controllers()
        .iter()
        .find_map(|c| c.tab_of(&web_view).and_then(|_| c.space_of(&web_view)));
    let session_space = super::with_session(session, |s| s.space().to_owned());
    if tab_space.is_none() || tab_space != session_space {
        GIFS.with(|gifs| {
            if let Some(gif) = gifs.borrow_mut().get_mut(&session) {
                gif.recording = false;
            }
        });
        return;
    }
    agent_snapshot(
        &web_view,
        None,
        Box::new(move |image| {
            if let Some(frame) = image.ok().and_then(|image| gif_frame(&image)) {
                GIFS.with(|gifs| {
                    let mut gifs = gifs.borrow_mut();
                    let Some(gif) = gifs
                        .get_mut(&session)
                        .filter(|gif| gif.generation == generation && gif.recording)
                    else {
                        return;
                    };
                    // An unchanged screen lengthens the previous frame instead of adding one.
                    match gif.frames.last_mut() {
                        Some(last) if last.rgba == frame.rgba => {
                            last.delay = last.delay.saturating_add(frame.delay);
                        }
                        _ => gif.frames.push(frame),
                    }
                });
            }
            super::exec::after(GIF_INTERVAL, move || capture_frame(session, generation));
        }),
    );
}

fn gif_frame(image: &NSBitmapImageRep) -> Option<GifFrame> {
    let (width, height) = pixel_size(image);
    let scale = (GIF_WIDTH / width).min(1.0);
    let small = resize(image, (width * scale).round(), (height * scale).round())?;
    let (width, height) = pixel_size(&small);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "frame sizes are small positive integers"
    )]
    let (w, h) = (width as usize, height as usize);
    let row = usize::try_from(small.bytesPerRow()).ok()?;
    let data = small.bitmapData();
    if data.is_null() || row < w * 4 {
        return None;
    }
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        // SAFETY: The bitmap holds `h` rows of `row` bytes; each row starts with `w` RGBA pixels.
        let line = unsafe { std::slice::from_raw_parts(data.add(y * row), w * 4) };
        rgba.extend_from_slice(line);
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "GIF_INTERVAL in hundredths fits in u16"
    )]
    let delay = (GIF_INTERVAL * 100.0).round() as u16;
    Some(GifFrame {
        width: u16::try_from(w).ok()?,
        height: u16::try_from(h).ok()?,
        rgba,
        delay,
    })
}

fn export(call: Call) {
    let frames = GIFS.with(|gifs| {
        gifs.borrow_mut().get_mut(&call.session).map(|gif| {
            gif.recording = false;
            std::mem::take(&mut gif.frames)
        })
    });
    let frames = match frames {
        Some(frames) if !frames.is_empty() => frames,
        _ => return call.finish(Err("there are no frames; call start_recording first".into())),
    };
    let name: String = call.arguments["filename"]
        .as_str()
        .unwrap_or("recording")
        .trim_end_matches(".gif")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let path = match super::requests::save_output(&call, GIF_FOLDER, &name, "gif", &[]) {
        Ok(path) => path,
        Err(message) => return call.finish(Err(message)),
    };
    let id = NEXT_EXPORT.with(|n| {
        n.set(n.get() + 1);
        n.get()
    });
    EXPORTS.with(|exports| exports.borrow_mut().insert(id, call));
    let count = frames.len();
    std::thread::spawn(move || {
        let result = write_gif(&path, frames).map(|()| path);
        super::on_main(move || {
            let Some(call) = EXPORTS.with(|exports| exports.borrow_mut().remove(&id)) else {
                return;
            };
            match result {
                Ok(path) => {
                    call.text(&json!({ "saved": path.display().to_string(), "frames": count }));
                }
                Err(message) => call.finish(Err(message)),
            }
        });
    });
}

fn write_gif(path: &std::path::Path, frames: Vec<GifFrame>) -> Result<(), String> {
    let width = frames.iter().map(|f| f.width).max().unwrap_or(1);
    let height = frames.iter().map(|f| f.height).max().unwrap_or(1);
    let file =
        std::fs::File::create(path).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    let mut encoder = gif::Encoder::new(std::io::BufWriter::new(file), width, height, &[])
        .map_err(|e| format!("cannot write the GIF: {e}"))?;
    encoder
        .set_repeat(gif::Repeat::Infinite)
        .map_err(|e| format!("cannot write the GIF: {e}"))?;
    for mut frame in frames {
        let mut image =
            gif::Frame::from_rgba_speed(frame.width, frame.height, &mut frame.rgba, GIF_SPEED);
        image.delay = frame.delay;
        encoder
            .write_frame(&image)
            .map_err(|e| format!("cannot write the GIF: {e}"))?;
    }
    Ok(())
}

type ImageDone = Box<dyn FnOnce(Result<Retained<NSBitmapImageRep>, String>)>;

/// Runs `capture` with the text of secret fields hidden in every frame (as the text tools
/// withhold it), and shows it again once the capture ends, whether it worked or not.
fn with_secrets_hidden(
    web_view: &WKWebView,
    capture: impl FnOnce(ImageDone) + 'static,
    done: ImageDone,
) {
    let target = web_view.retain();
    super::frames::list_all(web_view, move |frames| {
        if !frames.complete {
            return done(Err(
                "could not list every frame of the page, so card and code fields could not be hidden; the capture was not taken".into(),
            ));
        }
        let documents: Vec<Option<Retained<WKFrameInfo>>> = std::iter::once(None)
            .chain(frames.infos.into_iter().map(Some))
            .collect();
        let again = documents.clone();
        let page = target.clone();
        in_every_frame(&page, &documents, &PageCall::MaskSecrets, move || {
            capture(Box::new(move |image| {
                in_every_frame(&target, &again, &PageCall::UnmaskSecrets, move || {
                    done(image);
                });
            }));
        });
    });
}

/// Runs `call` in each of `documents` (`None` for the main frame), then `done`, whatever the
/// results.
fn in_every_frame(
    web_view: &WKWebView,
    documents: &[Option<Retained<WKFrameInfo>>],
    call: &PageCall,
    done: impl FnOnce() + 'static,
) {
    let left = std::rc::Rc::new(Cell::new(documents.len()));
    let done = std::rc::Rc::new(Cell::new(Some(done)));
    for document in documents {
        let (left, done) = (left.clone(), done.clone());
        super::exec::run_page_function_in(web_view, document.as_deref(), call, move |_| {
            left.set(left.get() - 1);
            if left.get() == 0
                && let Some(done) = done.take()
            {
                done();
            }
        });
    }
}

/// An agent's snapshot: `snapshot` with secret fields hidden.
fn agent_snapshot(web_view: &WKWebView, rect: Option<NSRect>, done: ImageDone) {
    let target = web_view.retain();
    with_secrets_hidden(web_view, move |done| snapshot(&target, rect, done), done);
}

/// An agent's capture of the whole page: `full_page` with secret fields hidden.
fn agent_full_page(web_view: &WKWebView, done: ImageDone) {
    let target = web_view.retain();
    with_secrets_hidden(web_view, move |done| full_page(&target, done), done);
}

pub(super) fn screenshot(call: Call, web_view: Retained<WKWebView>) {
    let source = PageSource::of(&web_view);
    let arguments = &call.arguments;
    if arguments["full_page"] == true {
        return agent_full_page(
            &web_view,
            Box::new(move |image| finish(call, source, image)),
        );
    }
    let reference = arguments["ref"].as_str().map(str::to_owned);
    let selector = arguments["selector"].as_str().map(str::to_owned);
    if reference.is_some() || selector.is_some() {
        let request = PageCall::Rect {
            reference,
            selector,
        };
        let target = web_view.clone();
        return run_page_function(&target, &request, move |result| {
            let rect = match result.and_then(decode::<Rect>) {
                Ok(rect) => rect,
                Err(message) => return call.finish(Err(message)),
            };
            // An element in a frame has a rect in the frame's viewport.
            let corner = PagePoint {
                x: rect.x,
                y: rect.y,
                label: String::new(),
                viewport: 0.0,
                native: false,
                target: None,
                moves: 0,
                local: (0.0, 0.0),
            };
            let reference = call.arguments["ref"].as_str().map(str::to_owned);
            let target = web_view.clone();
            super::frames::place(&target, reference.as_deref(), corner, move |corner| {
                let Some(corner) = corner else {
                    return call
                        .finish(Err("could not find where the frame is on the page".into()));
                };
                let rect = Rect {
                    x: corner.x,
                    y: corner.y,
                    ..rect
                };
                agent_snapshot(
                    &web_view,
                    Some(view_rect(&web_view, &rect)),
                    Box::new(move |image| finish(call, source, image)),
                );
            });
        });
    }
    let region = &arguments["region"];
    let rect = if region.is_object() {
        let side = |name: &str| region[name].as_f64();
        match (side("x"), side("y"), side("width"), side("height")) {
            (Some(x), Some(y), Some(width), Some(height)) if width > 0.0 && height > 0.0 => {
                Some(Rect {
                    x,
                    y,
                    width,
                    height,
                })
            }
            _ => {
                return call.finish(Err(
                    "region needs x, y, width and height (positive sizes)".into()
                ));
            }
        }
    } else {
        None
    };
    agent_snapshot(
        &web_view,
        rect.map(|rect| view_rect(&web_view, &rect)),
        Box::new(move |image| finish(call, source, image)),
    );
}

/// Part of a page captured by `capture_png`.
#[derive(Clone, Copy)]
pub(crate) enum Area {
    Visible,
    /// In the web view's (flipped) coordinates.
    Rect(NSRect),
    WholePage,
}

/// PNG of `area` of the page in `web_view`, for screenshots taken by the user.
pub(crate) fn capture_png(
    web_view: &WKWebView,
    area: Area,
    done: impl FnOnce(Result<Vec<u8>, String>) + 'static,
) {
    let done: ImageDone = Box::new(move |image| {
        done(image.and_then(|image| {
            encode(&image, NSBitmapImageFileType::PNG, None)
                .ok_or_else(|| "could not encode the screenshot".to_owned())
        }));
    });
    match area {
        Area::Visible => snapshot(web_view, None, done),
        Area::Rect(rect) => snapshot(web_view, Some(rect), done),
        Area::WholePage => full_page(web_view, done),
    }
}

/// `rect` in viewport CSS pixels, in the web view's coordinates.
fn view_rect(web_view: &WKWebView, rect: &Rect) -> NSRect {
    // SAFETY: Reads the zoom and insets of a web view on the main thread.
    let (zoom, insets) = unsafe {
        (
            web_view.pageZoom() * web_view.magnification(),
            web_view.obscuredContentInsets(),
        )
    };
    NSRect::new(
        NSPoint::new(rect.x * zoom + insets.left, rect.y * zoom + insets.top),
        NSSize::new(rect.width * zoom, rect.height * zoom),
    )
}

/// Keeps the PNG, saves it if asked, and returns a JPEG.
fn finish(call: Call, source: PageSource, image: Result<Retained<NSBitmapImageRep>, String>) {
    let image = match image {
        Ok(image) => image,
        Err(message) => return call.finish(Err(message)),
    };
    let Some(png) = encode(&image, NSBitmapImageFileType::PNG, None) else {
        return call.finish(Err("could not encode the screenshot".into()));
    };
    let mut contents = Vec::new();
    if call.arguments["save"] == true {
        match super::requests::save_output(&call, SCREENSHOT_FOLDER, "screenshot", "png", &png) {
            Ok(path) => contents.push(Content::Text(
                json!({ "saved": path.display().to_string() }).to_string(),
            )),
            Err(message) => return call.finish(Err(message)),
        }
    }
    let full = call.arguments["full_resolution"] == true;
    let (width, height) = pixel_size(&image);
    let mut scale = if full {
        1.0
    } else {
        (RETURN_WIDTH / width).min(1.0)
    };
    scale = scale.min(MAX_RETURN_SIDE / (height * scale).max(1.0) * scale);
    let shown = if scale < 1.0 {
        resize(&image, (width * scale).round(), (height * scale).round())
    } else {
        Some(image)
    };
    let Some(jpeg) =
        shown.and_then(|image| encode(&image, NSBitmapImageFileType::JPEG, Some(JPEG_QUALITY)))
    else {
        return call.finish(Err("could not encode the screenshot".into()));
    };
    LAST.with(|last| {
        last.borrow_mut()
            .insert(call.session, Screenshot { png, source })
    });
    contents.push(Content::Jpeg(
        NSData::with_bytes(&jpeg)
            .base64EncodedStringWithOptions(NSDataBase64EncodingOptions::empty())
            .to_string(),
    ));
    call.finish(Ok(contents));
}

/// Snapshot of the visible area, or of `rect` (in the view's coordinates) within it.
fn snapshot(web_view: &WKWebView, rect: Option<NSRect>, done: ImageDone) {
    if super::exec::shows_internal_page(web_view) {
        return done(Err(super::exec::INTERNAL_PAGE.into()));
    }
    let mtm = MainThreadMarker::from(web_view);
    // SAFETY: Creates a configuration and sets a rect in the view's coordinates.
    let configuration = unsafe {
        let configuration = WKSnapshotConfiguration::new(mtm);
        if let Some(rect) = rect {
            configuration.setRect(rect);
        }
        configuration
    };
    let done = Cell::new(Some(done));
    let completion = RcBlock::new(move |image: *mut NSImage, error: *mut NSError| {
        let Some(done) = done.take() else { return };
        // SAFETY: WebKit calls this on the main thread with an image or nil and an error or nil.
        let (image, error) = unsafe { (image.as_ref(), error.as_ref()) };
        match image.and_then(bitmap) {
            Some(image) => done(Ok(image)),
            None => done(Err(format!(
                "could not take a screenshot{}",
                error.map_or_default(|e| format!(": {}", e.localizedDescription()))
            ))),
        }
    });
    // SAFETY: Passes the configuration and a correctly typed handler.
    unsafe {
        web_view.takeSnapshotWithConfiguration_completionHandler(Some(&configuration), &completion);
    }
}

/// The whole page, rendered from a PDF of it.
fn full_page(web_view: &WKWebView, done: ImageDone) {
    if super::exec::shows_internal_page(web_view) {
        return done(Err(super::exec::INTERNAL_PAGE.into()));
    }
    let scale = web_view.window().map_or(2.0, |w| w.backingScaleFactor());
    let done = Cell::new(Some(done));
    let completion = RcBlock::new(move |data: *mut NSData, error: *mut NSError| {
        let Some(done) = done.take() else { return };
        // SAFETY: WebKit calls this on the main thread with PDF data or nil and an error or nil.
        let (data, error) = unsafe { (data.as_ref(), error.as_ref()) };
        let image = data
            .and_then(NSPDFImageRep::imageRepWithData)
            .and_then(|pdf| render_pdf(&pdf, scale));
        match image {
            Some(image) => done(Ok(image)),
            None => done(Err(format!(
                "could not capture the page{}",
                error.map_or_default(|e| format!(": {}", e.localizedDescription()))
            ))),
        }
    });
    // SAFETY: Passing nil captures the whole page; the handler is correctly typed.
    unsafe {
        web_view.createPDFWithConfiguration_completionHandler(None, &completion);
    }
}

fn render_pdf(pdf: &NSPDFImageRep, scale: f64) -> Option<Retained<NSBitmapImageRep>> {
    let size = pdf.bounds().size;
    if size.width <= 0.0 || size.height <= 0.0 {
        return None;
    }
    let scale = scale
        .min((MAX_PAGE_PIXELS / (size.width * size.height)).sqrt())
        .min(MAX_PAGE_HEIGHT / size.height);
    let width = (size.width * scale).round();
    let height = (size.height * scale).round();
    draw(width, height, |rect| {
        NSColor::whiteColor().set();
        NSRectFill(rect);
        pdf.drawInRect(rect);
    })
}

/// Pixel size of a bitmap.
#[expect(
    clippy::cast_precision_loss,
    reason = "image sizes are far below 2^52 pixels"
)]
fn pixel_size(image: &NSBitmapImageRep) -> (f64, f64) {
    (image.pixelsWide() as f64, image.pixelsHigh() as f64)
}

fn resize(image: &NSBitmapImageRep, width: f64, height: f64) -> Option<Retained<NSBitmapImageRep>> {
    draw(width, height, |rect| {
        image.drawInRect(rect);
    })
}

/// Draws into a new RGBA bitmap of `width` × `height` pixels.
fn draw(width: f64, height: f64, paint: impl FnOnce(NSRect)) -> Option<Retained<NSBitmapImageRep>> {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "rounded sizes within the capture limits"
    )]
    let (pixels_wide, pixels_high) = (width.max(1.0) as isize, height.max(1.0) as isize);
    // SAFETY: A null plane pointer lets AppKit allocate the buffer; the other values describe 8-bit RGBA.
    let rep = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            pixels_wide,
            pixels_high,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            0,
            0,
        )
    }?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    context.setImageInterpolation(NSImageInterpolation::High);
    paint(NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(width, height),
    ));
    context.flushGraphics();
    NSGraphicsContext::restoreGraphicsState_class();
    Some(rep)
}

fn bitmap(image: &NSImage) -> Option<Retained<NSBitmapImageRep>> {
    let tiff = image.TIFFRepresentation()?;
    NSBitmapImageRep::imageRepWithData(&tiff)
}

fn encode(
    image: &NSBitmapImageRep,
    kind: NSBitmapImageFileType,
    quality: Option<f64>,
) -> Option<Vec<u8>> {
    // SAFETY: Reads an AppKit constant.
    let keys = [unsafe { NSImageCompressionFactor }];
    let values: Vec<Retained<NSNumber>> = quality.map(NSNumber::new_f64).into_iter().collect();
    let objects: Vec<&AnyObject> = values.iter().map(|v| &**v as &AnyObject).collect();
    let properties = NSDictionary::from_slices(&keys[..objects.len()], &objects);
    // SAFETY: Passes a dictionary of AppKit property keys and NSNumber values.
    let data = unsafe { image.representationUsingType_properties(kind, &properties) }?;
    Some(data.to_vec())
}

/// The image upload_image puts into the page (a working-folder file or the last screenshot), and
/// where it comes from as the confirmation names it.
fn upload_source(call: &Call) -> Result<(UploadFile, String), String> {
    let filename = call.arguments["filename"]
        .as_str()
        .filter(|name| !name.trim().is_empty())
        .map(str::to_owned);
    let (name, shown, mime, bytes) = if let Some(text) = call.arguments["path"].as_str() {
        let path = super::requests::work_file(call, text)?;
        let mime = super::requests::mime_type(&path);
        if !mime.starts_with("image/") {
            return Err(format!("{text} is not an image"));
        }
        let bytes = std::fs::read(&path).map_err(|e| format!("cannot read {text}: {e}"))?;
        let name = super::requests::file_name(&path);
        let shown = super::requests::shown_path(call, &path);
        (name, shown, mime, bytes)
    } else {
        let shot = LAST
            .with(|last| last.borrow().get(&call.session).cloned())
            .ok_or_else(|| {
                "there is no screenshot yet; call page_screenshot first, or pass path".to_owned()
            })?;
        let shown = tr!(
            "agent-upload-screenshot",
            title = crate::ui::untrusted_line(&shot.source.title, SHOWN_TITLE_CHARS),
            url = crate::ui::untrusted_line(&shot.source.url, SHOWN_URL_CHARS)
        );
        (SCREENSHOT_NAME.to_owned(), shown, "image/png", shot.png)
    };
    let file = UploadFile {
        name: filename.unwrap_or(name),
        mime: mime.to_owned(),
        data: NSData::with_bytes(&bytes)
            .base64EncodedStringWithOptions(NSDataBase64EncodingOptions::empty())
            .to_string(),
    };
    Ok((file, shown))
}

/// The confirmation, and the file it shows, which the call passes once allowed.
pub(super) fn upload_image_reason(call: &Call) -> Result<(String, UploadFile), String> {
    // The real source is shown, then the name the page sees, which is the agent's choice.
    let (file, source) = upload_source(call)?;
    let reason = if call.arguments["path"].is_string() {
        let files = if file.name == source {
            source
        } else {
            format!("{source} → {}", file.name)
        };
        tr!("agent-risk-upload", files = files)
    } else {
        tr!(
            "agent-risk-upload-screenshot",
            source = source,
            name = file.name.as_str()
        )
    };
    Ok((reason, file))
}

pub(super) fn run_upload_image(mut call: Call, web_view: Retained<WKWebView>) {
    let Some(file) = call.approved_file.take() else {
        return call.finish(Err("upload_image was not confirmed".into()));
    };
    let drop = PageCall::Drop {
        reference: text_argument(&call.arguments, "ref"),
        file,
    };
    let target = web_view.clone();
    run_page_function(
        &target,
        &drop,
        move |result: Result<Value, String>| match result.and_then(decode::<ActionDone>) {
            Ok(done) => settle(call, web_view, done.done),
            Err(message) => call.finish(Err(message)),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_drawn_bitmaps() {
        let image = draw(4.0, 3.0, |rect| {
            NSColor::redColor().set();
            NSRectFill(rect);
        })
        .expect("bitmap");
        assert_eq!(pixel_size(&image), (4.0, 3.0));
        let png = encode(&image, NSBitmapImageFileType::PNG, None).expect("png");
        assert!(png.starts_with(b"\x89PNG"), "png header");
        let small = resize(&image, 2.0, 1.0).expect("resized");
        assert_eq!(pixel_size(&small), (2.0, 1.0));
    }
}
