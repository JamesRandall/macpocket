import Foundation
import Observation
import PocketKit

/// What Settings remembers.
@MainActor @Observable
final class AppSettings {
    static let shared = AppSettings()
    /// Self-tests keep their settings (and files) apart from the user's.
    nonisolated static let selfTestFolder: URL? = ProcessInfo.processInfo.environment["MACPOCKET_SELFTEST"].map { URL(fileURLWithPath: $0) }
    nonisolated static var isSelfTest: Bool { selfTestFolder != nil }
    nonisolated(unsafe) static let store: UserDefaults = {
        #if os(Linux)
        guard isSelfTest else { return KeptDefaults(suiteName: nil)! }
        #else
        guard isSelfTest else { return .standard }
        #endif
        let d = UserDefaults(suiteName: "com.accidentalfish.macpocket.selftest")!
        d.removePersistentDomain(forName: "com.accidentalfish.macpocket.selftest")
        return d
    }()
    /// Application Support/MacPocket.
    nonisolated static let folder: URL = {
        let base = selfTestFolder?.appendingPathComponent("Support")
            ?? URL.applicationSupportDirectory.appendingPathComponent("MacPocket")
        try? FileManager.default.createDirectory(at: base, withIntermediateDirectories: true)
        return base
    }()
    nonisolated static func folder(_ name: String) -> URL {
        let u = folder.appendingPathComponent(name)
        try? FileManager.default.createDirectory(at: u, withIntermediateDirectories: true)
        return u
    }

    private static func get<T>(_ key: String, _ or: T) -> T { store.object(forKey: key) as? T ?? or }
    private static func set(_ key: String, _ v: Any?) { store.set(v, forKey: key) }

    var displayStyle = DisplayStyle(rawValue: get("displayStyle", "")) ?? .lcd { didSet { Self.set("displayStyle", displayStyle.rawValue) } }
    var volume = get("volume", 0.8) { didSet { Self.set("volume", volume) } }
    var muted = get("muted", false) { didSet { Self.set("muted", muted) } }
    /// Which console it is, and what was chosen when it was first switched on.
    var model = get("model", "colour") { didSet { Self.set("model", model) } }
    var language = get("language", "english") { didSet { Self.set("language", language) } }
    var theme = get("theme", 0) { didSet { Self.set("theme", theme) } }
    /// A BIOS file's name in the BIOS folder; empty is MacPocket's own.
    var bios = get("bios", "") { didSet { Self.set("bios", bios) } }
    var rewindEnabled = get("rewind", true) { didSet { Self.set("rewind", rewindEnabled) } }
    var pauseInBackground = get("pauseInBackground", false) { didSet { Self.set("pauseInBackground", pauseInBackground) } }
    var servesAgents = get("servesAgents", true) { didSet { Self.set("servesAgents", servesAgents) } }
    var recentGames: [String] = get("recentGames", []) { didSet { Self.set("recentGames", recentGames) } }
    var keyMap: [UInt16: KeyAction] = KeyAction.load() { didSet { KeyAction.save(keyMap) } }

    func remember(_ game: URL) {
        recentGames = Array(([game.path] + recentGames.filter { $0 != game.path }).prefix(12))
    }

    func setup(model: String? = nil) -> ConsoleSetup {
        // (Self-tests are the same every time.)
        ConsoleSetup(model: model ?? self.model, language: language, theme: theme, time: Self.isSelfTest ? nil : .now, bios: biosFile?.path)
    }

    // MARK: BIOSes

    static var biosFolder: URL { folder("BIOS") }
    private static let biosSize = 65536
    var bioses: [String] {
        let files = (try? FileManager.default.contentsOfDirectory(at: Self.biosFolder, includingPropertiesForKeys: [.fileSizeKey])) ?? []
        return files.filter { (try? $0.resourceValues(forKeys: [.fileSizeKey]))?.fileSize == Self.biosSize }.map(\.lastPathComponent).sorted()
    }
    func addBIOS(_ u: URL) throws {
        guard (try? u.resourceValues(forKeys: [.fileSizeKey]))?.fileSize == Self.biosSize else { throw PocketError("“\(u.lastPathComponent)” isn’t a Neo Geo Pocket BIOS: they’re exactly 64K.") }
        let to = Self.biosFolder.appendingPathComponent(u.lastPathComponent)
        if to.standardizedFileURL != u.standardizedFileURL {
            try? FileManager.default.removeItem(at: to)
            try FileManager.default.copyItem(at: u, to: to)
        }
        bios = u.lastPathComponent
    }
    /// The one that's chosen, if it's there still.
    var biosFile: URL? {
        let u = Self.biosFolder.appendingPathComponent(bios)
        return !bios.isEmpty && FileManager.default.fileExists(atPath: u.path) ? u : nil
    }

    /// Something that comes with the app: in its Resources, or in the source tree's.
    nonisolated static func resource(_ name: String) -> URL? {
        #if os(Linux)
        Files.shared(name, source: "resources/" + name)
        #else
        [Bundle.main.resourceURL, URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../../resources").standardized]
            .compactMap { $0?.appendingPathComponent(name) }.first { FileManager.default.fileExists(atPath: $0.path) }
        #endif
    }
}

enum DisplayStyle: String, CaseIterable, Identifiable {
    case sharp, smooth, lcd
    var id: Self { self }
    var name: String {
        switch self {
        case .sharp: "Sharp Pixels"
        case .smooth: "Smooth"
        case .lcd: "LCD"
        }
    }
}
