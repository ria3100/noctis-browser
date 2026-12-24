// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The downloads page, `noctis://downloads`, shown in a tab.
//!
//! A `noctis:` URL scheme handler serves the page and file icons (`noctis://downloads/icon/<id>`).
//! The page script (`scripts::DOWNLOADS_PAGE`) is inlined in the HTML and runs in the page world;
//! it receives the whole list on every change and posts actions to the `noctisDownloads` handler,
//! which only accepts them from the main frame of a `noctis://downloads` page.

use objc2::rc::{Retained, Weak};
use objc2::runtime::ProtocolObject;
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage};
use objc2_foundation::{
    NSData, NSDate, NSDateFormatter, NSDateFormatterStyle, NSDictionary, NSError,
    NSHTTPURLResponse, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL,
    NSURLErrorDomain, NSURLErrorFileDoesNotExist, NSURLRequest,
};
use objc2_web_kit::{
    WKContentWorld, WKNavigationAction, WKNavigationType, WKScriptMessage, WKScriptMessageHandler,
    WKURLSchemeHandler, WKURLSchemeTask, WKUserContentController, WKWebView,
    WKWebViewConfiguration, WKWebsiteDataStore,
};
use url::Url;

use std::cell::RefCell;
use std::collections::HashMap;

use super::{WindowController, all_controllers};
use crate::cocoa::WebViewExt;
use crate::downloads::{self, Entry};
use crate::scripts::{self, DownloadsItem, DownloadsMessage, DownloadsPage, DownloadsStrings};
use crate::space::ProfileId;
use crate::ui::is_same_object;

pub(crate) const SCHEME: &str = "noctis";

pub(crate) const DOWNLOADS_URL: &str = "noctis://downloads";

const HOST: &str = "downloads";

const MESSAGE_NAME: &str = "noctisDownloads";

/// Path prefix of file icon URLs.
const ICON_PATH: &str = "/icon/";

/// Points of the icon on the page; rendered at twice this for Retina.
const ICON_POINTS: f64 = 32.0;

const PAGE_HTML: &str = include_str!("downloads_page.html");

define_class!(
    /// Serves `noctis:` URLs; one instance shared by all configurations.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisSchemeHandler"]
    struct SchemeHandler;

    unsafe impl NSObjectProtocol for SchemeHandler {}

    unsafe impl WKURLSchemeHandler for SchemeHandler {
        #[unsafe(method(webView:startURLSchemeTask:))]
        fn start_task(&self, _web_view: &WKWebView, task: &ProtocolObject<dyn WKURLSchemeTask>) {
            // SAFETY: WebKit passes a live task on the main thread; responses are sent before returning.
            unsafe { serve(task) };
        }

        #[unsafe(method(webView:stopURLSchemeTask:))]
        fn stop_task(&self, _web_view: &WKWebView, _task: &ProtocolObject<dyn WKURLSchemeTask>) {}
    }
);

define_class!(
    /// Receives actions from downloads pages.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisDownloadsMessageHandler"]
    struct MessageHandler;

    unsafe impl NSObjectProtocol for MessageHandler {}

    unsafe impl WKScriptMessageHandler for MessageHandler {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn did_receive_script_message(
            &self,
            _controller: &WKUserContentController,
            message: &WKScriptMessage,
        ) {
            // SAFETY: Called on the main thread; only reads the message, its frame and web view.
            let (body, frame, web_view) =
                unsafe { (message.body(), message.frameInfo(), message.webView()) };
            // SAFETY: No-argument getters of a live WKFrameInfo.
            let trusted = unsafe {
                let origin = frame.securityOrigin();
                frame.isMainFrame()
                    && origin.protocol().to_string() == SCHEME
                    && origin.host().to_string().eq_ignore_ascii_case(HOST)
            };
            let parsed = body
                .downcast_ref::<NSString>()
                .and_then(|json| serde_json::from_str::<DownloadsMessage>(&json.to_string()).ok());
            if let (true, Some(message), Some(web_view)) = (trusted, parsed, web_view) {
                handle(&web_view, &message);
            }
        }
    }
);

thread_local! {
    static SCHEME_HANDLER: Retained<SchemeHandler> = {
        let mtm = MainThreadMarker::new().expect("web view configurations are created on the main thread");
        // SAFETY: An NSObject subclass that is ready to use after init.
        unsafe { msg_send![SchemeHandler::alloc(mtm), init] }
    };
    static MESSAGE_HANDLER: Retained<MessageHandler> = {
        let mtm = MainThreadMarker::new().expect("web view configurations are created on the main thread");
        // SAFETY: An NSObject subclass that is ready to use after init.
        unsafe { msg_send![MessageHandler::alloc(mtm), init] }
    };
}

/// Registers the `noctis:` scheme and the page's message handler on a fresh configuration.
pub(crate) fn install(mtm: MainThreadMarker, configuration: &WKWebViewConfiguration) {
    // SAFETY: On the main thread, configures a configuration that has not been used by a web view
    // yet. The handlers live in thread_locals for the app's lifetime.
    unsafe {
        SCHEME_HANDLER.with(|handler| {
            configuration.setURLSchemeHandler_forURLScheme(
                Some(ProtocolObject::from_ref(&**handler)),
                &NSString::from_str(SCHEME),
            );
        });
        MESSAGE_HANDLER.with(|handler| {
            configuration
                .userContentController()
                .addScriptMessageHandler_contentWorld_name(
                    ProtocolObject::from_ref(&**handler),
                    &WKContentWorld::pageWorld(mtm),
                    &NSString::from_str(MESSAGE_NAME),
                );
        });
    }
}

thread_local! {
    /// Web views where Noctis itself is about to open one of its pages.
    static APP_LOADS: RefCell<Vec<Weak<WKWebView>>> = const { RefCell::new(Vec::new()) };
}

/// Who started a main-frame navigation to one of Noctis's pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AppPageOpener {
    /// Noctis (the address bar, menus, restoring tabs).
    App,
    /// One of Noctis's pages.
    AppPage,
    /// Back, forward or reload.
    History,
    /// A web page (a link, a script, a form or a redirect).
    WebPage,
}

fn may_open(opener: AppPageOpener) -> bool {
    opener != AppPageOpener::WebPage
}

fn is_app_url(url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| url.scheme() == SCHEME)
}

/// Noctis is about to load `url` in `web_view` itself (`load_request`, restoring a tab).
pub(crate) fn expect_app_load(web_view: &WKWebView, url: &str) {
    if is_app_url(url) {
        APP_LOADS.with(|loads| {
            let mut loads = loads.borrow_mut();
            loads.retain(|w| w.load().is_some());
            loads.push(Weak::from(web_view));
        });
    }
}

/// Takes the mark `expect_app_load` left for `web_view`.
fn take_app_load(web_view: &WKWebView) -> bool {
    APP_LOADS.with(|loads| {
        let mut loads = loads.borrow_mut();
        let found = loads
            .iter()
            .position(|w| w.load().is_some_and(|w| is_same_object(&*w, web_view)));
        found.map(|index| loads.swap_remove(index)).is_some()
    })
}

/// Whether a main-frame navigation to one of Noctis's pages may go ahead: web pages can't open
/// them, so that they never see Noctis's data or run while the app treats the tab as its page.
pub(crate) fn may_open_app_page(web_view: &WKWebView, action: &WKNavigationAction) -> bool {
    // SAFETY: No-argument getters of the action WebKit passed to the delegate.
    let (navigation_type, source) = unsafe { (action.navigationType(), action.sourceFrame()) };
    let from_app_page = source.is_some_and(|frame| {
        // SAFETY: No-argument getters of a live WKFrameInfo.
        unsafe { frame.securityOrigin().protocol().to_string() == SCHEME }
    });
    let opener = if take_app_load(web_view) {
        AppPageOpener::App
    } else if from_app_page {
        AppPageOpener::AppPage
    } else if matches!(
        navigation_type,
        WKNavigationType::BackForward | WKNavigationType::Reload
    ) {
        AppPageOpener::History
    } else {
        AppPageOpener::WebPage
    };
    may_open(opener)
}

/// Whether `url` is the downloads page.
pub(crate) fn is_downloads_url(url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| url.scheme() == SCHEME && is_host(&url))
}

/// Hosts of non-special schemes keep their case.
fn is_host(url: &Url) -> bool {
    url.host_str()
        .is_some_and(|host| host.eq_ignore_ascii_case(HOST))
}

/// Answers a `noctis:` request: the page, a file icon, or "file not found".
///
/// # Safety
/// `task` must be a live task WebKit passed to the scheme handler, on the main thread.
unsafe fn serve(task: &ProtocolObject<dyn WKURLSchemeTask>) {
    // SAFETY: Guaranteed by the caller.
    let request = unsafe { task.request() };
    let Some(url) = request.URL() else {
        return;
    };
    let parsed = url
        .absoluteString()
        .and_then(|u| Url::parse(&u.to_string()).ok());
    // Icons go only to the downloads page, so other pages cannot probe which downloads exist.
    let from_page = request
        .mainDocumentURL()
        .and_then(|u| u.absoluteString())
        .is_some_and(|u| is_downloads_url(&u.to_string()));
    let body = parsed.filter(is_host).and_then(|u| match u.path() {
        "" | "/" => Some(("text/html; charset=utf-8", page_html().into_bytes())),
        _ if !from_page => None,
        path => path
            .strip_prefix(ICON_PATH)
            .and_then(|id| id.parse().ok())
            .and_then(icon_png)
            .map(|png| ("image/png", png)),
    });
    // SAFETY: Guaranteed by the caller; every call answers the task exactly once.
    unsafe {
        if let Some((content_type, bytes)) = body {
            let headers = NSDictionary::from_slices(
                &[
                    &*NSString::from_str("Content-Type"),
                    &*NSString::from_str("Content-Security-Policy"),
                    &*NSString::from_str("Cache-Control"),
                ],
                &[
                    &*NSString::from_str(content_type),
                    &*NSString::from_str(
                        "default-src 'none'; img-src noctis:; style-src 'unsafe-inline'; \
                             script-src 'unsafe-inline'",
                    ),
                    &*NSString::from_str("no-store"),
                ],
            );
            let Some(response) = NSHTTPURLResponse::initWithURL_statusCode_HTTPVersion_headerFields(
                NSHTTPURLResponse::alloc(),
                &url,
                200,
                None,
                Some(&headers),
            ) else {
                return;
            };
            task.didReceiveResponse(&response);
            task.didReceiveData(&NSData::with_bytes(&bytes));
            task.didFinish();
        } else {
            let error = NSError::errorWithDomain_code_userInfo(
                NSURLErrorDomain,
                NSURLErrorFileDoesNotExist,
                None,
            );
            task.didFailWithError(&error);
        }
    }
}

fn page_html() -> String {
    // Inlined in a <script> element, so "</" must not end it early.
    let script = scripts::DOWNLOADS_PAGE.replace("</", "<\\/");
    PAGE_HTML
        .replace("{lang}", crate::i18n::language())
        .replace("{title}", &html_escape(&tr!("downloads-title")))
        .replace("{script}", &script)
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The download's icon as a PNG at 2x.
fn icon_png(id: u64) -> Option<Vec<u8>> {
    let mtm = MainThreadMarker::new()?;
    let entry = downloads::manager(mtm)
        .entries(true)
        .into_iter()
        .find(|e| e.id == id)?;
    png(&entry.icon())
}

fn png(image: &NSImage) -> Option<Vec<u8>> {
    let mut rect = NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(ICON_POINTS * 2.0, ICON_POINTS * 2.0),
    );
    // SAFETY: `rect` is a valid, writable rect; no context or hints are passed.
    let cg_image =
        unsafe { image.CGImageForProposedRect_context_hints(&raw mut rect, None, None) }?;
    let rep = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &cg_image);
    // SAFETY: Passes an empty properties dictionary.
    let data = unsafe {
        rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }?;
    Some(data.to_vec())
}

fn handle(web_view: &WKWebView, message: &DownloadsMessage) {
    let mtm = MainThreadMarker::from(web_view);
    let manager = downloads::manager(mtm);
    match *message {
        DownloadsMessage::Ready => render(web_view, &page_state(mtm, in_private_window(web_view))),
        DownloadsMessage::Open { id } => manager.open(id),
        DownloadsMessage::Reveal { id } => manager.reveal(id),
        DownloadsMessage::Cancel { id } => manager.cancel(id),
        DownloadsMessage::Pause { id } => manager.pause(id),
        DownloadsMessage::Resume { id } => manager.resume(id),
        DownloadsMessage::Retry { id } => manager.retry(id),
        DownloadsMessage::Remove { id } => manager.remove(id),
        DownloadsMessage::Clear => manager.clear(),
        DownloadsMessage::OpenSource { id } => {
            if let Some(url) = manager.source_url(id)
                && let Some(url) = NSURL::URLWithString(&NSString::from_str(&url))
                && let Some(controller) = all_controllers()
                    .into_iter()
                    .find(|c| c.tab_of(web_view).is_some())
            {
                controller.open_from_page(&NSURLRequest::requestWithURL(&url));
            }
        }
    }
}

/// Downloads pages in private windows also list downloads from private windows.
fn in_private_window(web_view: &WKWebView) -> bool {
    all_controllers()
        .into_iter()
        .find(|c| c.tab_of(web_view).is_some())
        .is_some_and(|c| c.is_private())
}

fn page_state(mtm: MainThreadMarker, private: bool) -> DownloadsPage {
    let formatter = day_formatter();
    let mut last_day: Option<(i64, String)> = None;
    let items = downloads::manager(mtm)
        .entries(private)
        .iter()
        .map(|entry| {
            let day = day_label(&formatter, entry.started, &mut last_day);
            item(entry, day)
        })
        .collect();
    DownloadsPage {
        strings: DownloadsStrings {
            title: tr!("downloads-title"),
            search: tr!("downloads-search"),
            clear_all: tr!("downloads-clear-all"),
            empty: tr!("downloads-empty"),
            no_match: tr!("downloads-no-match"),
            show_in_finder: tr!("downloads-show-in-finder"),
            cancel: tr!("downloads-cancel"),
            pause: tr!("downloads-pause"),
            resume: tr!("downloads-resume"),
            retry: tr!("downloads-retry"),
            remove: tr!("downloads-remove"),
        },
        items,
    }
}

fn item(entry: &Entry, day: String) -> DownloadsItem {
    // The query changes when the icon would, so WebKit doesn't reuse a stale one.
    let variant = if entry.existing_file().is_some() {
        "file"
    } else {
        "type"
    };
    DownloadsItem {
        id: entry.id,
        name: entry.name.clone(),
        url: entry.url.clone(),
        status: entry.status_text(),
        day,
        icon: format!("{DOWNLOADS_URL}{ICON_PATH}{}?{variant}", entry.id),
        progress: entry.fraction(),
        running: entry.is_running(),
        paused: entry.is_paused(),
        retryable: entry.can_retry(),
        available: entry.existing_file().is_some(),
    }
}

fn day_formatter() -> Retained<NSDateFormatter> {
    let formatter = NSDateFormatter::new();
    formatter.setDateStyle(NSDateFormatterStyle::FullStyle);
    formatter.setTimeStyle(NSDateFormatterStyle::NoStyle);
    formatter.setDoesRelativeDateFormatting(true);
    formatter.setLocale(Some(&super::sidebar_widgets::clock_locale()));
    formatter
}

/// "Today", "Yesterday" or the full date; formatted once per local day.
fn day_label(
    formatter: &NSDateFormatter,
    seconds: u64,
    last: &mut Option<(i64, String)>,
) -> String {
    #[expect(clippy::cast_precision_loss, reason = "Unix seconds fit in an f64")]
    let date = NSDate::dateWithTimeIntervalSince1970(seconds as f64);
    let offset = objc2_foundation::NSTimeZone::localTimeZone().secondsFromGMTForDate(&date);
    #[expect(clippy::cast_possible_wrap, reason = "Unix seconds fit in an i64")]
    let local_day = (seconds as i64 + offset as i64).div_euclid(86_400);
    if let Some((day, label)) = last
        && *day == local_day
    {
        return label.clone();
    }
    let label = formatter.stringFromDate(&date).to_string();
    *last = Some((local_day, label.clone()));
    label
}

fn render(web_view: &WKWebView, page: &DownloadsPage) {
    web_view.evaluate_script(&scripts::downloads_render(page), None);
}

thread_local! {
    /// Hidden web views for downloads of profiles with no open tab, kept while the profile has
    /// downloads going on.
    static HIDDEN_DOWNLOAD_VIEWS: RefCell<HashMap<ProfileId, Retained<WKWebView>>> =
        RefCell::new(HashMap::new());
}

fn store_of(web_view: &WKWebView) -> Retained<WKWebsiteDataStore> {
    // SAFETY: Reads the configuration and data store of a web view on the main thread.
    unsafe { web_view.configuration().websiteDataStore() }
}

/// A web view of any window whose site data is `store`, preferring shown tabs.
pub(crate) fn store_download_web_view(store: &WKWebsiteDataStore) -> Option<Retained<WKWebView>> {
    let controllers = all_controllers();
    let active = controllers.iter().filter_map(|c| c.active_web_view());
    let all: Vec<Retained<WKWebView>> = controllers
        .iter()
        .flat_map(|c| {
            c.ivars()
                .tabs
                .borrow()
                .iter()
                .map(|t| t.web_view.clone())
                .collect::<Vec<_>>()
        })
        .collect();
    active
        .chain(all)
        .find(|web_view| is_same_object(&*store_of(web_view), store))
}

/// A web view with `profile`'s site data: an open one, else a hidden one made for downloads.
pub(crate) fn profile_download_web_view(profile: &ProfileId) -> Option<Retained<WKWebView>> {
    let mtm = MainThreadMarker::new()?;
    let configuration = crate::webkit::profile_configuration(mtm, profile);
    // SAFETY: Reads the data store of a configuration on the main thread.
    let store = unsafe { configuration.websiteDataStore() };
    if let Some(web_view) = store_download_web_view(&store) {
        return Some(web_view);
    }
    Some(HIDDEN_DOWNLOAD_VIEWS.with(|views| {
        views
            .borrow_mut()
            .entry(profile.clone())
            .or_insert_with(|| {
                // SAFETY: Creates a web view with the profile's configuration on the main thread.
                unsafe {
                    WKWebView::initWithFrame_configuration(
                        WKWebView::alloc(mtm),
                        NSRect::ZERO,
                        &configuration,
                    )
                }
            })
            .clone()
    }))
}

/// A web view to resume or restart an older download without a recorded profile in: the active
/// one of a window of the same kind (so private downloads keep using the private data store).
pub(crate) fn download_web_view(private: bool) -> Option<Retained<WKWebView>> {
    all_controllers()
        .into_iter()
        .filter(|c| c.is_private() == private)
        .find_map(|c| c.active_web_view())
}

/// Updates every open downloads page, the toolbar buttons and their panels.
pub(crate) fn downloads_changed() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let controllers = all_controllers();
    let pages: Vec<Retained<WKWebView>> = controllers
        .iter()
        .flat_map(|c| c.downloads_page_web_views())
        .collect();
    let mut states: [Option<DownloadsPage>; 2] = [None, None];
    for web_view in &pages {
        let private = in_private_window(web_view);
        let state = states[usize::from(private)].get_or_insert_with(|| page_state(mtm, private));
        render(web_view, state);
    }
    for controller in &controllers {
        controller.refresh_downloads_button();
    }
    let in_use = downloads::manager(mtm).profiles_in_use();
    HIDDEN_DOWNLOAD_VIEWS.with(|views| {
        views
            .borrow_mut()
            .retain(|profile, _| in_use.contains(profile));
    });
}

/// Drops the hidden web view kept for `profile`'s downloads, so its data store can be removed.
pub(crate) fn forget_hidden_download_view(profile: &ProfileId) {
    let view = HIDDEN_DOWNLOAD_VIEWS.with(|views| views.borrow_mut().remove(profile));
    drop(view);
}

impl WindowController {
    /// Switches to a downloads tab in the current space, or opens one.
    pub(crate) fn show_downloads_page(&self) {
        let scope = self.current_scope();
        let existing = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .find(|tab| {
                tab.scope == scope && tab_url(tab).is_some_and(|url| is_downloads_url(&url))
            })
            .map(|tab| tab.id);
        if let Some(id) = existing {
            self.activate_tab(id);
            return;
        }
        if let Ok(url) = Url::parse(DOWNLOADS_URL) {
            self.add_tab(scope, Some(&url));
        }
    }

    fn downloads_page_web_views(&self) -> Vec<Retained<WKWebView>> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .filter(|tab| tab.pending.is_none())
            .filter(|tab| {
                crate::page_url::committed(&tab.web_view).is_some_and(|u| is_downloads_url(&u))
            })
            .map(|tab| tab.web_view.clone())
            .collect()
    }
}

/// The tab's URL, including tabs restored but not loaded yet.
fn tab_url(tab: &super::Tab) -> Option<String> {
    if let Some(pending) = &tab.pending {
        return Some(pending.url.clone());
    }
    tab.web_view
        .url()
        .and_then(|u| u.absoluteString())
        .map(|u| u.to_string())
}

#[cfg(test)]
mod tests {
    use super::{AppPageOpener, is_app_url, is_downloads_url, may_open};

    #[test]
    fn web_pages_cannot_open_app_pages() {
        assert!(may_open(AppPageOpener::App));
        assert!(may_open(AppPageOpener::AppPage));
        assert!(may_open(AppPageOpener::History));
        assert!(!may_open(AppPageOpener::WebPage));
        assert!(is_app_url("noctis://downloads"));
        assert!(is_app_url("NOCTIS://downloads"));
        assert!(!is_app_url("https://noctis.example/"));
    }

    #[test]
    fn recognizes_the_downloads_url() {
        assert!(is_downloads_url("noctis://downloads"));
        assert!(is_downloads_url("noctis://downloads/"));
        assert!(is_downloads_url("NOCTIS://Downloads"));
        assert!(!is_downloads_url("noctis://settings"));
        assert!(!is_downloads_url("https://downloads"));
        assert!(!is_downloads_url("noctis://downloadsx"));
    }
}
