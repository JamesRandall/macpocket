import CPocket
import Foundation

public typealias JSON = [String: Any]

public struct PocketError: LocalizedError, Sendable {
    public let message: String
    public init(_ message: String) { self.message = message }
    public var errorDescription: String? { message }
}

public struct Picture: Sendable {
    public static let size = (width: 160, height: 152)
    public var width = Self.size.width, height = Self.size.height
    /// RGBA, a byte each.
    public var pixels = [UInt32](repeating: 0xFF00_0000, count: Self.size.width * Self.size.height)
    public var number: UInt64 = 0
    public init() {}
    /// Its dots are square.
    public var aspect: Double { Double(width) / Double(height) }
}

/// The stick and the buttons, as the core numbers them.
public struct Buttons: OptionSet, Sendable, Hashable, Codable {
    public let rawValue: UInt8
    public init(rawValue: UInt8) { self.rawValue = rawValue }
    public static let names = ["up", "down", "left", "right", "a", "b", "option"]
    public init?(name: String) {
        guard let i = Self.names.firstIndex(of: name.lowercased()) else { return nil }
        self.init(rawValue: 1 << UInt8(i))
    }
    public static let up = Buttons(rawValue: 1), down = Buttons(rawValue: 2), left = Buttons(rawValue: 4), right = Buttons(rawValue: 8)
    public static let a = Buttons(rawValue: 0x10), b = Buttons(rawValue: 0x20), option = Buttons(rawValue: 0x40)
}

/// Which console it is, and what its owner chose when they first switched it on.
public struct ConsoleSetup: Sendable, Equatable {
    public static let models = ["colour", "grey"], languages = ["english", "japanese"]
    /// The colours that a grey game's shown in on the colour console, as the core numbers them.
    public static let themes = ["Greys", "Browns", "Blues", "Greens", "Pinks"]
    public var model = "colour", language = "english", theme = 0
    /// What time it is there: otherwise it's always the same, so that everything's repeatable.
    public var time: Date?
    /// A console's own BIOS, in place of MacPocket's.
    public var bios: String?
    public init(model: String = "colour", language: String = "english", theme: Int = 0, time: Date? = nil, bios: String? = nil) {
        (self.model, self.language, self.theme, self.time, self.bios) = (model, language, theme, time, bios)
    }
    fileprivate var json: JSON {
        var j: JSON = ["model": model, "language": language, "theme": theme]
        // (It's told the time as a clock on the wall would.)
        if let time { j["time"] = Int(time.timeIntervalSince1970) + TimeZone.current.secondsFromGMT(for: time) }
        if let bios { j["bios"] = bios }
        return j
    }
}

/// A console with a cartridge in: the Rust core's session. Not thread-safe: use it from one thread at a time.
public final class Pocket: @unchecked Sendable {
    public enum Stop: Int32 { case ran, frame, debugger }
    public static let soundRate = Double(POCKET_SOUND_RATE)
    public static let thumbnailSize = (width: Int(POCKET_THUMB_WIDTH), height: Int(POCKET_THUMB_HEIGHT))

    private let s: OpaquePointer
    /// Its clocks, a second: they're what time's counted in.
    public let hz: Double
    public let refreshRate: Double

    /// A ROM, or a program's source, which is assembled.
    public init(path: String, setup: ConsoleSetup = ConsoleSetup()) throws {
        var error: UnsafeMutablePointer<CChar>?
        let json = String(decoding: try JSONSerialization.data(withJSONObject: setup.json.merging(["path": path]) { x, _ in x }), as: UTF8.self)
        guard let made = pocket_new(json, &error) else { throw PocketError(Self.take(error) ?? "The console couldn’t start.") }
        s = made
        hz = pocket_hz(made)
        refreshRate = pocket_refresh_rate(made)
    }

    deinit { pocket_free(s) }

    private static func take(_ p: UnsafeMutablePointer<CChar>?) -> String? {
        guard let p else { return nil }
        defer { pocket_string_free(p) }
        return String(cString: p)
    }

    public func run(clocks: UInt64) -> Stop { Stop(rawValue: pocket_run(s, clocks)) ?? .ran }
    public var now: UInt64 { pocket_now(s) }
    /// It's switched itself off: the program asked, or went wrong.
    public var isCrashed: Bool { pocket_crashed(s) }

    public func picture() -> Picture {
        var p = Picture(), w: UInt32 = 0, h: UInt32 = 0
        guard let px = pocket_frame(s, &w, &h, &p.number), w > 0, h > 0 else { return p }
        p.width = Int(w); p.height = Int(h)
        p.pixels = Array(UnsafeBufferPointer(start: px, count: p.width * p.height))
        return p
    }

    /// Video memory as a picture: "tiles", "map", "sprites", "sprite", "palette" or "screen".
    public func picture(of what: String, _ arguments: JSON = [:]) -> (width: Int, height: Int, pixels: [UInt32])? {
        guard let json = try? JSONSerialization.data(withJSONObject: arguments) else { return nil }
        var w: UInt32 = 0, h: UInt32 = 0, n = 0
        guard let p = pocket_picture(s, what, String(decoding: json, as: UTF8.self), &w, &h, &n) else { return nil }
        defer { pocket_bytes_free(p, n) }
        let px = [UInt32](unsafeUninitializedCapacity: n / 4) { b, count in
            memcpy(b.baseAddress!, p, n / 4 * 4)
            count = n / 4
        }
        return (Int(w), Int(h), px)
    }

    /// 48 kHz, left and right.
    public func takeAudio(_ buffer: inout [Int16]) -> Int {
        buffer.withUnsafeMutableBufferPointer { pocket_audio(s, $0.baseAddress, $0.count) }
    }

    public func input(_ b: Buttons) { pocket_input(s, b.rawValue) }

    // MARK: Commands

    private static func command(_ s: OpaquePointer?, _ name: String, _ arguments: JSON) throws -> Any {
        let json = try JSONSerialization.data(withJSONObject: arguments)
        let reply = take(pocket_command(s, name, String(decoding: json, as: UTF8.self))) ?? "{}"
        let r = try JSONSerialization.jsonObject(with: Data(reply.utf8)) as? JSON ?? [:]
        if let e = r["error"] as? String { throw PocketError(e) }
        return r["ok"] ?? NSNull()
    }

    @discardableResult
    public func command(_ name: String, _ arguments: JSON = [:]) throws -> Any { try Self.command(s, name, arguments) }
    public func object(_ name: String, _ arguments: JSON = [:]) -> JSON { (try? command(name, arguments)) as? JSON ?? [:] }
    public func list(_ name: String, _ arguments: JSON = [:]) -> [JSON] { (try? command(name, arguments)) as? [JSON] ?? [] }
    /// The few commands that don't need a console: "look", "build", "buttons".
    @discardableResult
    public static func command(_ name: String, _ arguments: JSON = [:]) throws -> Any { try command(nil, name, arguments) }

    /// Memory as the processor sees it, but without setting anything off.
    public func peek(_ address: UInt32, _ count: Int) -> [UInt8] {
        var b = [UInt8](repeating: 0, count: count)
        pocket_peek(s, address, &b, count)
        return b
    }
    @discardableResult
    public func poke(_ address: UInt32, _ bytes: [UInt8]) -> Bool { pocket_poke(s, address, bytes, bytes.count) }

    // MARK: States, and what the cartridge keeps

    private func data(_ get: (UnsafeMutablePointer<Int>) -> UnsafeMutablePointer<UInt8>?) -> Data {
        var n = 0
        guard let p = get(&n) else { return Data() }
        defer { pocket_bytes_free(p, n) }
        return Data(bytes: p, count: n)
    }
    public func saveState() -> Data { data { pocket_save_state(s, $0) } }
    public func loadState(_ d: Data) throws {
        let e = d.withUnsafeBytes { pocket_load_state(s, $0.bindMemory(to: UInt8.self).baseAddress, $0.count) }
        if let e = Self.take(e) { throw PocketError(e) }
    }
    /// What's been saved on the cartridge: empty if nothing has.
    public var ram: Data { data { pocket_ram(s, $0) } }
    /// Goes up when there's something new to keep.
    public var ramChanges: UInt64 { pocket_ram_changes(s) }
    @discardableResult
    public func loadRAM(_ d: Data) -> Bool {
        d.withUnsafeBytes { pocket_load_ram(s, $0.bindMemory(to: UInt8.self).baseAddress, $0.count) }
    }

    public func thumbnail(_ index: Int) -> (at: UInt64, pixels: [UInt32]) {
        var p = [UInt32](repeating: 0, count: Self.thumbnailSize.width * Self.thumbnailSize.height)
        return (pocket_thumbnail(s, index, &p), p)
    }
}
