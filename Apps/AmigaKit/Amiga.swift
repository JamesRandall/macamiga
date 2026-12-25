import CAmiga
import Foundation

public typealias JSON = [String: Any]
/// For taking something between threads that's only ever used by one at a time.
public struct Box<T>: @unchecked Sendable {
    public let value: T
    public init(_ v: T) { value = v }
}

public struct AmigaError: LocalizedError, Sendable {
    public let message: String
    public init(_ message: String) { self.message = message }
    public var errorDescription: String? { message }
}

/// A whole frame, blanking and all.
public struct Picture: Sendable {
    /// RGBA, a byte each.
    public var pixels: [UInt32] = [0xFF00_0000]
    /// 912 across a line, or 1824 in superhires.
    public var width = 1
    /// Rows: one for each line, or two when it's interlaced.
    public var rows = 1
    public var interlaced = false
    /// Where there's been a picture: hires pixels and lines.
    public var used = Area.television
    public var isNTSC = false
    public var number: UInt64 = 0
    public init() {}

    /// Part of it: in hires pixels across, and lines down.
    public struct Area: Sendable, Equatable {
        public var x: Double, y: Double, width: Double, height: Double
        public init(_ x: Double, _ y: Double, _ width: Double, _ height: Double) { (self.x, self.y, self.width, self.height) = (x, y, width, height) }
        /// What a television shows.
        public static let television = Area(208, 26, 704, 286)
        public static let ntscTelevision = Area(208, 21, 704, 241)
        public var right: Double { x + width }
        public var bottom: Double { y + height }
    }
    public var television: Area { isNTSC ? .ntscTelevision : .television }
    /// All that isn't blanking.
    public var everything: Area { isNTSC ? Area(190, 14, 722, 249) : Area(190, 16, 722, 297) }
    public var lines: Double { Double(rows) / (interlaced ? 2 : 1) }
    /// How tall a line is, for a hires pixel's width.
    public var lineHeight: Double { isNTSC ? 2.4 : 2 }
}

/// What a controller port can have in it.
public enum PortDevice: String, CaseIterable, Sendable, Identifiable, Codable {
    case mouse, joystick, cd32, nothing
    public var id: Self { self }
    public var name: String {
        switch self {
        case .mouse: "Mouse"
        case .joystick: "Joystick"
        case .cd32: "CD32 controller"
        case .nothing: "Nothing"
        }
    }
}

/// What's held on a joystick, a CD32 controller or a mouse.
public struct Stick: OptionSet, Sendable, Hashable {
    public let rawValue: UInt16
    public init(rawValue: UInt16) { self.rawValue = rawValue }
    public static let up = Stick(rawValue: 1), down = Stick(rawValue: 2), left = Stick(rawValue: 4), right = Stick(rawValue: 8)
    public static let fire = Stick(rawValue: 16), fire2 = Stick(rawValue: 32), fire3 = Stick(rawValue: 64)
    public static let green = Stick(rawValue: 128), yellow = Stick(rawValue: 256), play = Stick(rawValue: 512), back = Stick(rawValue: 1024), forward = Stick(rawValue: 2048)
    public static let leftButton = fire, rightButton = fire2, middleButton = fire3
    /// By the core's names for them.
    public static let named: [(name: String, bit: Stick)] = [("up", .up), ("down", .down), ("left", .left), ("right", .right), ("fire", .fire), ("fire2", .fire2), ("fire3", .fire3), ("green", .green), ("yellow", .yellow), ("play", .play), ("back", .back), ("forward", .forward)]
}

/// Everything that's held: keys by the Amiga's codes for them, and what's on the two ports.
public struct Held: Sendable, Equatable {
    public var keys: Set<UInt8> = []
    public var ports: [Stick] = [[], []]
    public init() {}
    public init(keys: Set<UInt8>, ports: [Stick] = [[], []]) { (self.keys, self.ports) = (keys, ports) }
}

public enum Keys {
    /// Every key's name and code, as the core has them.
    public static let named: [(name: String, code: UInt8)] = ((try? Amiga.command("keys")) as? [[String: Any]] ?? []).map { ($0["name"] as? String ?? "", UInt8($0["code"] as? Int ?? 0)) }
    private static let byName = Dictionary(named.map { ($0.name.lowercased(), $0.code) }, uniquingKeysWith: { a, _ in a })
    public static func code(_ name: String) -> UInt8? { byName[name.lowercased()] }

    public struct Stroke: Sendable { public let code: UInt8, shift: Bool }
    private static let characters: [Character: Stroke] = {
        let all = (32..<127).map { Character(UnicodeScalar($0)) }
        let l = (try? Amiga.command("character", ["text": String(all)])) as? [Any] ?? []
        var d: [Character: Stroke] = [:]
        for (c, s) in zip(all, l) {
            guard let s = s as? [String: Any], let code = s["code"] as? Int else { continue }
            d[c] = Stroke(code: UInt8(code), shift: s["shift"] as? Bool ?? false)
        }
        return d
    }()
    /// The keys that type a character, with the American keymap the system starts with.
    public static func stroke(_ c: Character) -> Stroke? { characters[c] }
}

public struct Lights: OptionSet, Sendable, Hashable {
    public let rawValue: UInt32
    public init(rawValue: UInt32) { self.rawValue = rawValue }
    public static let power = Lights(rawValue: 1), writing = Lights(rawValue: 32), hardDisc = Lights(rawValue: 64), typing = Lights(rawValue: 128)
    public static let capsLock = Lights(rawValue: 256), halted = Lights(rawValue: 512)
    /// A program's been put in, and the system hasn't got as far as loading it.
    public static let starting = Lights(rawValue: 1024)
    /// Any of the motors.
    public static let floppies = Lights(rawValue: 30)
    public static func drive(_ n: Int) -> Lights { Lights(rawValue: 2 << UInt32(n)) }
}

/// An Amiga: the Rust core's session. Not thread-safe: use it from one thread at a time.
public final class Amiga: @unchecked Sendable {
    public enum Stop: Int32 { case ran, frame, debugger }
    public static let thumbnailSize = (width: Int(AMIGA_THUMB_WIDTH), height: Int(AMIGA_THUMB_HEIGHT))
    public static let soundRate = 48_000.0
    /// Samples of each channel for an oscilloscope.
    public static let scopeLength = 1024

    private let s: OpaquePointer

    /// As the core's `set_machine` takes it: a model, the ROM's path, and what's different from how it was sold.
    public init(machine: [String: Any]) throws {
        var error: UnsafeMutablePointer<CChar>?
        let json = String(decoding: try JSONSerialization.data(withJSONObject: machine), as: UTF8.self)
        guard let made = amiga_new(json, &error) else { throw AmigaError(Self.take(error) ?? "The Amiga couldn’t start.") }
        s = made
    }

    deinit { amiga_free(s) }

    private static func take(_ p: UnsafeMutablePointer<CChar>?) -> String? {
        guard let p else { return nil }
        defer { amiga_string_free(p) }
        return String(cString: p)
    }

    /// Colour clocks a second: they're what time's counted in.
    public var hz: Double { amiga_hz(s) }
    public var frameRate: Double { amiga_rate(s) }
    public func run(clocks: UInt64) -> Stop { Stop(rawValue: amiga_run(s, clocks)) ?? .ran }
    public var now: UInt64 { amiga_now(s) }

    public func picture() -> Picture {
        var f = AmigaFrame()
        amiga_frame(s, &f)
        var p = Picture()
        (p.width, p.interlaced, p.number, p.isNTSC) = (Int(f.width), f.interlaced, f.number, amiga_rate(s) > 55 && f.rows < 560)
        guard let px = f.pixels else { return p }
        let w = p.width, all = UnsafeBufferPointer(start: px, count: w * Int(f.rows))
        if p.interlaced {
            p.rows = Int(f.rows)
            p.pixels = Array(all)
        } else {
            p.rows = Int(f.rows) / 2
            p.pixels = Array(unsafeUninitializedCapacity: w * p.rows) { b, n in
                for y in 0..<p.rows { (b.baseAddress! + y * w).initialize(from: px + y * 2 * w, count: w) }
                n = w * p.rows
            }
        }
        if f.left < f.right, f.top < f.bottom {
            p.used = Picture.Area(Double(f.left) * 2, Double(f.top), Double(f.right - f.left) * 2, Double(f.bottom - f.top))
        } else { p.used = p.television }
        return p
    }

    /// 48 kHz, left and right.
    public func takeAudio(_ buffer: inout [Float]) -> Int {
        buffer.withUnsafeMutableBufferPointer { amiga_audio(s, $0.baseAddress!, $0.count) }
    }
    /// The four channels' latest samples, one after another.
    public func scope() -> [Int8] {
        var b = [Int8](repeating: 0, count: 4 * Self.scopeLength)
        amiga_scope(s, &b)
        return b
    }

    public func key(_ code: UInt8, down: Bool) { amiga_key(s, code, down) }
    public func mouse(dx: Double, dy: Double) { amiga_mouse(s, dx, dy) }
    /// Sends the pointer somewhere: hires pixels and lines, in the whole frame.
    public func point(x: Double, y: Double) { amiga_point(s, x / 2, y) }
    public func port(_ n: Int, _ held: Stick) { amiga_port(s, UInt8(n), held.rawValue, 128, 128) }
    /// Changes what's held from one thing to another.
    public func hold(_ h: Held, was: Held) {
        for k in was.keys.subtracting(h.keys) { key(k, down: false) }
        // (The likes of Shift go down before what they're for.)
        for k in h.keys.subtracting(was.keys).sorted(by: >) { key(k, down: true) }
        for i in 0..<2 where h.ports[i] != was.ports[i] { port(i, h.ports[i]) }
    }

    public var lights: Lights { Lights(rawValue: amiga_lights(s)) }
    /// How often each drive's head has stepped.
    public var steps: [UInt32] { var n: [UInt32] = [0, 0, 0, 0]; amiga_steps(s, &n); return n }
    /// Drives whose disc isn't as its file is; bit 4 is hard discs.
    public var unsaved: UInt32 { amiga_unsaved(s) }
    public var printed: UInt64 { amiga_printed(s) }
    public var screenText: String { Self.take(amiga_screen_text(s)) ?? "" }
    /// Who had each clock of each line of the last frame: 228 to a line.
    public func owners() -> [UInt8] {
        var b = [UInt8](repeating: 0, count: 228 * 330)
        b.removeLast(b.count - amiga_owners(s, &b, b.count))
        return b
    }

    // MARK: Commands

    private static func command(_ s: OpaquePointer?, _ name: String, _ arguments: [String: Any]) throws -> Any {
        let json = try JSONSerialization.data(withJSONObject: arguments)
        let reply = take(amiga_command(s, name, String(decoding: json, as: UTF8.self))) ?? "{}"
        let r = try JSONSerialization.jsonObject(with: Data(reply.utf8)) as? [String: Any] ?? [:]
        if let e = r["error"] as? String { throw AmigaError(e) }
        return r["ok"] ?? NSNull()
    }

    @discardableResult
    public func command(_ name: String, _ arguments: [String: Any] = [:]) throws -> Any { try Self.command(s, name, arguments) }
    public func object(_ name: String, _ arguments: [String: Any] = [:]) -> [String: Any] {
        (try? command(name, arguments)) as? [String: Any] ?? [:]
    }
    public func list(_ name: String, _ arguments: [String: Any] = [:]) -> [[String: Any]] {
        (try? command(name, arguments)) as? [[String: Any]] ?? []
    }
    /// The few commands that don't need a machine: "look", "image", "new_disc", "new_hard_disc", "rom", "models", "config", "keys", "character".
    @discardableResult
    public static func command(_ name: String, _ arguments: [String: Any] = [:]) throws -> Any { try command(nil, name, arguments) }

    /// Memory as the processor sees it, but without setting anything off.
    public func peek(_ address: UInt32, _ count: Int) -> [UInt8] {
        var b = [UInt8](repeating: 0, count: count)
        amiga_peek(s, address, &b, count)
        return b
    }
    @discardableResult
    public func poke(_ address: UInt32, _ bytes: [UInt8]) -> Bool { amiga_poke(s, address, bytes, bytes.count) }

    // MARK: States

    public func saveState() -> Data {
        var n = 0
        guard let p = amiga_save_state(s, &n) else { return Data() }
        defer { amiga_bytes_free(p, n) }
        return Data(bytes: p, count: n)
    }
    public func loadState(_ d: Data) throws {
        let e = d.withUnsafeBytes { amiga_load_state(s, $0.bindMemory(to: UInt8.self).baseAddress!, $0.count) }
        if let e = Self.take(e) { throw AmigaError(e) }
    }

    public func thumbnail(_ index: Int) -> (at: UInt64, pixels: [UInt32]) {
        var p = [UInt32](repeating: 0, count: Self.thumbnailSize.width * Self.thumbnailSize.height)
        return (amiga_thumbnail(s, index, &p), p)
    }
}
