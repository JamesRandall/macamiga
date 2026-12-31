import AmigaKit
import Foundation

/// What agent tools and the debug adapter drive: an Amiga of their own, or the app's.
public protocol AgentMachine: AnyObject {
    /// Uses the Amiga between slices of emulation.
    func use<T>(_ body: @escaping (Amiga) throws -> T) throws -> T
    /// Runs on for up to so many emulated seconds, holding these keys.
    /// Returns why the debugger stopped it, if it did.
    func advance(seconds: Double, input: Held?) throws -> [String: Any]?
    /// The Amiga's its own to run, between calls. (An app can be paused.)
    func setRunning(_ running: Bool) throws
    var isRunning: Bool { get }
    /// Runs at its own speed for as long as `going` says (it’s asked many
    /// times a second), or until it’s stopped. Returns why the debugger did.
    func runOn(while going: () -> Bool) throws -> [String: Any]?
    /// Ends an `advance` early.
    func interrupt()
    /// Puts in a disc or program, as the user would, with the core's options for `open`.
    func open(_ path: String, _ options: [String: Any]) throws -> Any
    /// Changes the hardware, which restarts it. Says what it is now.
    func setMachine(_ changes: [String: Any]) throws -> Any
    var setup: MachineSetup { get }
    var roms: ROMLibrary { get }
}

/// An Amiga without a window, which only runs when asked.
public final class HeadlessMachine: AgentMachine, @unchecked Sendable {
    private var amiga: Amiga
    public private(set) var setup: MachineSetup
    public let roms: ROMLibrary
    private let lock = NSRecursiveLock()

    public init(setup: MachineSetup = MachineSetup(), roms: ROMLibrary) throws {
        (self.setup, self.roms) = (setup, roms)
        amiga = try Amiga(machine: setup.description(roms: roms))
    }

    public func use<T>(_ body: @escaping (Amiga) throws -> T) throws -> T {
        lock.lock(); defer { lock.unlock() }
        return try body(amiga)
    }

    public func setMachine(_ changes: [String: Any]) throws -> Any {
        lock.lock(); defer { lock.unlock() }
        let s = setup.changed(by: changes)
        // What's been written is kept first, as the old one's going.
        for c in ["save_floppies", "save_hard_discs"] { _ = try amiga.command(c) }
        amiga = try Amiga(machine: s.description(roms: roms))
        setup = s
        return try amiga.command("machine")
    }

    /// (From another thread, to stop a long run.)
    private var interrupted = false
    public func interrupt() { interrupted = true }

    public func advance(seconds: Double, input: Held?) throws -> [String: Any]? {
        lock.lock(); defer { lock.unlock() }
        interrupted = false
        if let input { amiga.hold(input, was: Held()) }
        defer { if let input { amiga.hold(Held(), was: input) } }
        let end = amiga.now + UInt64(max(0, seconds) * amiga.hz), frame = UInt64(amiga.hz / amiga.frameRate)
        var sound = [Float](repeating: 0, count: 8192)
        while amiga.now < end, !interrupted {
            let stop = amiga.run(clocks: min(end - amiga.now, frame))
            _ = amiga.takeAudio(&sound)
            if stop == .debugger { return amiga.object("stop_reason") }
        }
        return nil
    }

    public func runOn(while going: () -> Bool) throws -> [String: Any]? {
        var next = Date()
        while going() {
            if let why = try advance(seconds: 1 / 50.0, input: nil) { return why }
            next += 1 / 50.0
            let wait = next.timeIntervalSinceNow
            if wait > 0 { Thread.sleep(forTimeInterval: wait) } else if wait < -0.5 { next = Date() }
        }
        return nil
    }

    public func setRunning(_ running: Bool) throws {
        if running { throw AmigaError("This Amiga has no window, so it only runs while a tool runs it: use “run”.") }
    }
    public var isRunning: Bool { false }

    public func open(_ path: String, _ options: [String: Any]) throws -> Any {
        let copies = AgentPaths.supportDirectory + "/Discs"
        try? FileManager.default.createDirectory(atPath: copies, withIntermediateDirectories: true)
        return try use { try $0.command("open", options.merging(["path": path, "copies": copies]) { _, p in p }) }
    }
}

public enum AgentPaths {
    public static var supportDirectory: String {
        let e = ProcessInfo.processInfo.environment
        if let u = e["MACAMIGA_SUPPORT"] { return u }
        #if os(Linux)
        // The XDG data folder's.
        return (e["XDG_DATA_HOME"].flatMap { $0.hasPrefix("/") ? $0 : nil } ?? NSHomeDirectory() + "/.local/share") + "/MacAmiga"
        #else
        return NSHomeDirectory() + "/Library/Application Support/MacAmiga"
        #endif
    }

    /// The ROM that's built in, beside this program in the app or in the source tree; and the user's own.
    public static func roms() throws -> ROMLibrary {
        let exe = (Bundle.main.executableURL ?? URL(fileURLWithPath: CommandLine.arguments[0])).resolvingSymlinksInPath()
        var places = [exe.deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("Resources/roms")]
        #if os(Linux)
        places.append(exe.deletingLastPathComponent().appendingPathComponent("share/roms"))
        #endif
        var up = exe.deletingLastPathComponent()
        for _ in 0..<8 {
            places.append(up.appendingPathComponent("resources/roms"))
            up.deleteLastPathComponent()
        }
        guard let u = places.first(where: { FileManager.default.fileExists(atPath: $0.appendingPathComponent("aros-rom.bin").path) }) else { throw AmigaError("Can’t find the Amiga’s ROM.") }
        return ROMLibrary(folder: URL(fileURLWithPath: supportDirectory + "/ROMs"), builtIn: u)
    }
}
