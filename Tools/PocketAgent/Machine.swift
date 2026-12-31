import Foundation
import PocketKit

/// What agent tools and the debug adapter drive: a console of their own, or the app's.
public protocol AgentMachine: AnyObject {
    /// Uses the console between slices of emulation. Fails if there's no cartridge in.
    func use<T>(_ body: @escaping (Pocket) throws -> T) throws -> T
    /// Runs on for up to so many emulated seconds, with these held.
    /// Returns why the debugger stopped it, if it did.
    func advance(seconds: Double, input: Buttons?) throws -> [String: Any]?
    /// The console's its own to run, between calls. (An app can be paused.)
    func setRunning(_ running: Bool) throws
    var isRunning: Bool { get }
    /// Runs at its own speed for as long as `going` says (it’s asked many
    /// times a second), or until it’s stopped. Returns why the debugger did.
    func runOn(while going: () -> Bool) throws -> [String: Any]?
    /// Ends an `advance` early.
    func interrupt()
    /// Puts a cartridge in and switches on, as the user would. Says what it is.
    func open(_ path: String, model: String?) throws -> Any
}

public let noCartridge = PocketError("There’s no cartridge in: use “open” first.")

/// A console without a window, which only runs when asked.
public final class HeadlessMachine: AgentMachine, @unchecked Sendable {
    private var pocket: Pocket?
    private let lock = NSRecursiveLock()

    public init() {}

    public func use<T>(_ body: @escaping (Pocket) throws -> T) throws -> T {
        lock.lock(); defer { lock.unlock() }
        guard let pocket else { throw noCartridge }
        return try body(pocket)
    }

    /// (From another thread, to stop a long run.)
    private var interrupted = false
    public func interrupt() { interrupted = true }

    public func advance(seconds: Double, input: Buttons?) throws -> [String: Any]? {
        lock.lock(); defer { lock.unlock() }
        guard let pocket else { throw noCartridge }
        interrupted = false
        if let input { pocket.input(input) }
        defer { if input != nil { pocket.input([]) } }
        let end = pocket.now + UInt64(max(0, seconds) * pocket.hz)
        var sound = [Int16](repeating: 0, count: 8192)
        while pocket.now < end, !interrupted {
            let stop = pocket.run(clocks: min(end - pocket.now, 120_000))
            _ = pocket.takeAudio(&sound)
            if stop == .debugger { return pocket.object("stop_reason") }
        }
        return nil
    }

    public func runOn(while going: () -> Bool) throws -> [String: Any]? {
        var next = Date()
        while going() {
            if let why = try advance(seconds: 1 / 60.0, input: nil) { return why }
            next += 1 / 60.0
            let wait = next.timeIntervalSinceNow
            if wait > 0 { Thread.sleep(forTimeInterval: wait) } else if wait < -0.5 { next = Date() }
        }
        return nil
    }

    public func setRunning(_ running: Bool) throws {
        if running { throw PocketError("This console has no window, so it only runs while a tool runs it: use “run”.") }
    }
    public var isRunning: Bool { false }

    public func open(_ path: String, model: String?) throws -> Any {
        let s = try Pocket(path: path, setup: ConsoleSetup(model: model ?? "colour"))
        lock.lock(); defer { lock.unlock() }
        pocket = s
        return try s.command("cartridge")
    }
}

/// Source that's assembled as it's opened.
public func isSource(_ path: String) -> Bool { ["s", "asm"].contains((path as NSString).pathExtension.lowercased()) }

public enum AgentPaths {
    #if os(Linux)
    /// The XDG data folder's.
    public static var supportDirectory: String {
        let data = ProcessInfo.processInfo.environment["XDG_DATA_HOME"].flatMap { $0.hasPrefix("/") ? $0 : nil } ?? NSHomeDirectory() + "/.local/share"
        return data + "/MacPocket"
    }
    #else
    public static var supportDirectory: String { NSHomeDirectory() + "/Library/Application Support/MacPocket" }
    #endif
}
