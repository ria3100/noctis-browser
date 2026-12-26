// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation
import NoctisUIBridge

/// Sends actions to Rust. They are queued and run after the current event, so a view may send
/// from anywhere, including while Rust is updating it.
struct RustBridge {
    let view: UInt64

    func send(_ action: Action) {
        guard let json = try? JSONEncoder().encode(action) else { return }
        json.withUnsafeBytes { bytes in
            noctis_ui_action(view, bytes.baseAddress?.assumingMemoryBound(to: UInt8.self), bytes.count)
        }
    }
}

/// Decodes `len` bytes of JSON from Rust.
nonisolated func decode<T: Decodable>(_ type: T.Type, _ json: UnsafePointer<UInt8>?, _ len: Int) -> T? {
    guard let json else { return nil }
    return try? JSONDecoder().decode(type, from: Data(bytes: json, count: len))
}

/// A value for a Fluent variable.
nonisolated public protocol L10nArgument: Encodable, Sendable {}
extension String: L10nArgument {}
extension Int: L10nArgument {}

/// Looks up a UI string in Rust's Fluent catalogs. Called by the generated `L10n` keys.
nonisolated func localized(_ key: String, _ args: [String: any L10nArgument] = [:]) -> String {
    var argsJSON: String?
    if !args.isEmpty {
        let object = args.mapValues { AnyEncodable($0) }
        argsJSON = (try? JSONEncoder().encode(object)).flatMap { String(data: $0, encoding: .utf8) }
    }
    let raw: UnsafeMutablePointer<CChar>? = key.withCString { key in
        if let argsJSON {
            return argsJSON.withCString { noctis_ui_text(key, $0) }
        }
        return noctis_ui_text(key, nil)
    }
    guard let raw else { return key }
    defer { noctis_ui_free_string(raw) }
    return String(cString: raw)
}

nonisolated private struct AnyEncodable: Encodable {
    let value: any Encodable
    init(_ value: any Encodable) { self.value = value }
    func encode(to encoder: any Encoder) throws { try value.encode(to: encoder) }
}

/// Measures a round trip: decodes a snapshot from Rust, encodes an action and sends it back.
@_cdecl("noctis_ui_ping")
nonisolated public func noctisUIPing(_ view: UInt64, _ json: UnsafePointer<UInt8>?, _ len: Int) {
    guard decode(SettingsSnapshot.self, json, len) != nil,
          let action = try? JSONEncoder().encode(Action.ping(sequence: view)) else { return }
    action.withUnsafeBytes { bytes in
        noctis_ui_action(view, bytes.baseAddress?.assumingMemoryBound(to: UInt8.self), bytes.count)
    }
}

/// A bare C call each way, for comparison with the JSON round trip.
@_cdecl("noctis_ui_ping_raw")
nonisolated public func noctisUIPingRaw(_ sequence: UInt64) -> UInt64 {
    noctis_ui_pong_raw(sequence + 1)
}

/// The space dots' layout rule for the tests: the width of each dot, negative when only the current
/// one has its full size.
@_cdecl("noctis_ui_strip_cell")
nonisolated public func noctisUIStripCell(_ width: Double, _ dots: Int64, _ gaps: Int64, _ gap: Double) -> Double {
    let layout = StripDotLayout(width: width, dots: Int(dots), gaps: Int(gaps), gap: gap)
    return layout.large ? layout.cell : -layout.cell
}
