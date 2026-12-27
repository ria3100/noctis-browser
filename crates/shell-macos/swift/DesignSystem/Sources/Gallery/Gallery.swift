// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import AppKit
import SwiftUI

/// Every part in every state, in light and dark, with switches for the accessibility settings.
public struct DesignGallery: View {
    @State private var page: GalleryPage = .foundations
    @State private var settings = GallerySettings()
    @State private var width = GalleryWindowController.exportWidth
    let windowGlass: WindowGlassLook

    /// - Parameter windowGlass: The values of the app's own windows, which the sample shows.
    public init(windowGlass: WindowGlassLook) {
        self.windowGlass = windowGlass
    }

    public var body: some View {
        NavigationSplitView {
            List(GalleryPage.allCases, selection: $page) { page in
                Label(page.title, systemImage: page.symbol).tag(page)
            }
            .navigationSplitViewColumnWidth(min: 180, ideal: 200)
        } detail: {
            ScrollView {
                GalleryPageView(page: page, settings: settings.fitted(to: width), windowGlass: windowGlass)
            }
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
            .defaultScrollAnchor(.topLeading)
            .toolbar {
                ToolbarItemGroup {
                    Toggle("Increase Contrast", isOn: $settings.increaseContrast)
                    Toggle("Reduce Transparency", isOn: $settings.reduceTransparency)
                    Toggle("Reduce Motion", isOn: $settings.reduceMotion)
                }
            }
        }
        // The window's smallest size.
        .frame(minWidth: 800, minHeight: 500)
    }
}

/// The gallery's window, and image export of every page for regression checks.
public final class GalleryWindowController: NSWindowController {
    public static let exportWidth: CGFloat = 1320

    public init(windowGlass: WindowGlassLook) {
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 1240, height: 860),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        window.title = "Design Gallery"
        window.contentViewController = NSHostingController(rootView: DesignGallery(windowGlass: windowGlass))
        window.setContentSize(NSSize(width: 1240, height: 860))
        window.isReleasedWhenClosed = false
        super.init(window: window)
    }

    required init?(coder: NSCoder) { nil }

    /// Captures every page with each set of settings into `directory` as
    /// `<page><settings>.png`, in a separate window kept behind the others.
    public static func export(to directory: URL, windowGlass: WindowGlassLook, log: @escaping (String) -> Void = { _ in }) async {
        let variants = [
            GallerySettings(),
            GallerySettings(increaseContrast: true),
            GallerySettings(reduceTransparency: true),
        ]
        let window = NSWindow(
            contentRect: NSRect(x: 40, y: 40, width: exportWidth, height: 800),
            styleMask: [.borderless],
            backing: .buffered,
            defer: false
        )
        window.isReleasedWhenClosed = false
        window.backgroundColor = .windowBackgroundColor
        try? FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        for settings in variants {
            for page in GalleryPage.allCases {
                let host = NSHostingView(rootView: GalleryPageView(page: page, settings: settings, windowGlass: windowGlass)
                    .frame(width: exportWidth)
                    .background(ColorRole.window))
                let height = host.fittingSize.height
                window.contentView = host
                window.setFrame(NSRect(x: 40, y: 40, width: exportWidth, height: height), display: true)
                window.orderBack(nil)
                try? await Task.sleep(for: .milliseconds(700))
                let file = directory.appendingPathComponent("\(page.rawValue)\(settings.suffix).png")
                capture(window: window, to: file)
                log("GALLERY \(file.lastPathComponent) \(Int(height))")
            }
        }
        window.orderOut(nil)
    }

    private static func capture(window: NSWindow, to file: URL) {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
        process.arguments = ["-x", "-o", "-l\(window.windowNumber)", file.path]
        try? process.run()
        process.waitUntilExit()
    }
}
