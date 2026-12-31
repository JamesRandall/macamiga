import Foundation

/// A model as Commodore sold it.
public struct AmigaModel: Identifiable, Sendable {
    public let name: String, title: String, year: Int, about: String
    /// The versions of Kickstart that suit it, best first.
    public let kickstarts: [Int]
    public let asSold: MachineSetup
    public var id: String { name }
    /// Such as "A500".
    public var short: String { title.replacingOccurrences(of: "Amiga ", with: "A").replacingOccurrences(of: " Plus", with: "+") }

    public static let all: [AmigaModel] = ((try? Amiga.command("models")) as? [[String: Any]] ?? []).compactMap { m in
        guard let n = m["name"] as? String, let c = m["config"] as? [String: Any] else { return nil }
        return AmigaModel(name: n, title: m["title"] as? String ?? n, year: m["year"] as? Int ?? 0, about: m["about"] as? String ?? "", kickstarts: m["kickstarts"] as? [Int] ?? [], asSold: MachineSetup(c))
    }.sorted { order($0.name) < order($1.name) }
    private static func order(_ n: String) -> Int { ["a500", "a1200", "a500plus", "a600", "a1000", "a2000", "a3000", "a4000", "cd32", "cdtv"].firstIndex(of: n) ?? 99 }
    public static func named(_ n: String) -> AmigaModel { all.first { $0.name == n } ?? all[0] }

    /// Those with nowhere to put a floppy drive of their own have none.
    public var hasNoFloppy: Bool { asSold.floppies.allSatisfy { $0 == 0 } }
    public var hasZorro: Bool { ["a2000", "a3000", "a4000"].contains(name) }
    public var hasZorro3: Bool { ["a3000", "a4000"].contains(name) }
    public var hasAGA: Bool { asSold.chipset == "aga" }
}

/// A particular machine: a model, what's fitted to it, its ROM and its hard discs.
public struct MachineSetup: Codable, Equatable, Sendable {
    public struct HardDisc: Codable, Equatable, Sendable, Hashable {
        public var path: String
        public var readOnly = false
        public init(path: String, readOnly: Bool = false) { (self.path, self.readOnly) = (path, readOnly) }
        public var name: String { ((path as NSString).lastPathComponent as NSString).deletingPathExtension }
    }
    public var model = "a500"
    public var chipset = "ocs"
    public var cpu = "68000"
    public var mhz = 7.09
    public var fpu = false
    public var ntsc = false
    /// K of each sort.
    public var chip = 512, slow = 512, fast = 0, fast32 = 0, zorro3 = 0
    /// Each drive: 0 there isn't one, 1 double density, 2 high density.
    public var floppies = [1, 0, 0, 0]
    public var clock = true
    /// A ROM's file name in the library; empty for the best there is for the model; "aros" for the one that's built in.
    public var rom = ""
    public var hardDiscs: [HardDisc] = []

    public init() {}
    /// From the core's description, or an agent's.
    public init(_ d: [String: Any]) { apply(d) }
    public mutating func apply(_ d: [String: Any]) {
        if let v = d["model"] as? String { model = v }
        if let v = d["chipset"] as? String { chipset = v }
        if let v = d["cpu"] as? String { cpu = v }
        if let v = (d["mhz"] as? NSNumber)?.doubleValue { mhz = v }
        if let v = d["fpu"] as? Bool { fpu = v }
        if let v = d["ntsc"] as? Bool { ntsc = v }
        if let v = d["chip"] as? Int { chip = v }
        if let v = d["slow"] as? Int { slow = v }
        if let v = d["fast"] as? Int { fast = v }
        if let v = d["fast32"] as? Int { fast32 = v }
        if let v = d["zorro3"] as? Int { zorro3 = v }
        if let v = d["floppies"] as? [Int] { floppies = Array((v + [0, 0, 0, 0]).prefix(4)) }
        if let v = d["clock"] as? Bool { clock = v }
        if let v = d["rom"] as? String { rom = v }
        if let v = d["hardDiscs"] as? [Any] {
            hardDiscs = v.compactMap { h in
                if let p = h as? String { return HardDisc(path: p) }
                let h = h as? [String: Any]
                return (h?["path"] as? String).map { HardDisc(path: $0, readOnly: h?["readOnly"] as? Bool ?? false) }
            }
        }
    }
    /// This with something changed; a different model comes as it was sold, but for its hard discs.
    public func changed(by d: [String: Any]) -> MachineSetup {
        var s = self
        if let m = d["model"] as? String, m != model { s = AmigaModel.named(m).asSold; s.model = m; s.hardDiscs = hardDiscs; s.rom = "" }
        s.apply(d)
        return s
    }

    /// As the core takes it. The hard discs' paths have to be real.
    public func description(roms: ROMLibrary) throws -> [String: Any] {
        guard let r = roms.choose(self) else { throw AmigaError("The Kickstart ROM “\(rom)” isn’t in the ROM library any more.") }
        var d: [String: Any] = ["model": model, "chipset": chipset, "cpu": cpu, "mhz": mhz, "fpu": fpu, "ntsc": ntsc, "chip": chip, "slow": slow, "fast": fast, "fast32": fast32, "zorro3": zorro3,
                                "floppies": floppies, "clock": clock, "rom": r.rom.path]
        if let e = r.extended { d["extended"] = e.path }
        for h in hardDiscs where !FileManager.default.fileExists(atPath: h.path) { throw AmigaError("The hard disc “\(h.name)” isn’t where it was, in \((h.path as NSString).deletingLastPathComponent).") }
        d["hardDiscs"] = hardDiscs.map { ["path": $0.path, "readOnly": $0.readOnly] as [String: Any] }
        return d
    }

    public var info: AmigaModel { .named(model) }
    public static func size(_ k: Int) -> String { k < 1024 ? "\(k)K" : k % 1024 == 0 ? "\(k / 1024) MB" : "\((Double(k) / 1024).formatted(.number.precision(.fractionLength(1)))) MB" }
    public var memory: Int { chip + slow + fast + fast32 + zorro3 }
    public var speed: String { "\(mhz.formatted(.number.precision(.fractionLength(0...1)))) MHz" }
    /// Such as "68020, 14.2 MHz · 2 MB chip, 8 MB fast".
    public var summary: String {
        var m = ["\(Self.size(chip)) chip"]
        if slow > 0 { m.append("\(Self.size(slow)) slow") }
        if fast + fast32 + zorro3 > 0 { m.append("\(Self.size(fast + fast32 + zorro3)) fast") }
        return "\(cpu), \(speed) · \(m.joined(separator: ", "))"
    }
}

/// The Kickstart ROMs there are: the user's own, in a folder, and AROS, which comes with MacAmiga.
public final class ROMLibrary: @unchecked Sendable {
    public struct ROM: Identifiable, Sendable, Equatable {
        public let url: URL, name: String, version: Int, revision: Int, models: [String], crc: UInt32, size: Int, sound: Bool, extended: Bool, known: Bool
        /// Its file's name; "aros" for the one that's built in.
        public let id: String
        public var isBuiltIn: Bool { id == "aros" }
        public func suits(_ m: AmigaModel) -> Bool { isBuiltIn || models.contains(m.name) || m.kickstarts.contains(version) }
        fileprivate init?(_ u: URL, id: String? = nil) {
            guard let d = (try? Amiga.command("rom", ["path": u.path])) as? [String: Any] else { return nil }
            (url, self.id) = (u, id ?? u.lastPathComponent)
            (name, version, revision) = (d["name"] as? String ?? "", d["version"] as? Int ?? 0, d["revision"] as? Int ?? 0)
            (models, size, crc) = (d["models"] as? [String] ?? [], d["size"] as? Int ?? 0, UInt32(d["crc"] as? Int ?? 0))
            guard !models.isEmpty else { return nil }
            (sound, extended, known) = (d["sound"] as? Bool ?? false, d["extended"] as? Bool ?? false, d["known"] as? Bool ?? false)
        }
    }
    public let folder: URL
    private let aros: ROM?, arosExtended: URL
    private let lock = NSLock()
    private var known: [ROM] = []

    /// `builtIn` has aros-rom.bin and aros-ext.bin.
    public init(folder: URL, builtIn: URL) {
        self.folder = folder
        aros = ROM(builtIn.appendingPathComponent("aros-rom.bin"), id: "aros")
        arosExtended = builtIn.appendingPathComponent("aros-ext.bin")
        reload()
    }
    public func reload() {
        let l = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil, options: .skipsHiddenFiles)) ?? []
        let r = l.filter { $0.pathExtension.lowercased() != "key" }.compactMap { ROM($0) }.sorted { ($0.version, $0.revision, $0.id) < ($1.version, $1.revision, $1.id) }
        lock.withLock { known = r }
    }
    /// The user's Kickstarts, then AROS.
    public var kickstarts: [ROM] { lock.withLock { known.filter { !$0.extended } } + [aros].compactMap(\.self) }
    public var extended: [ROM] { lock.withLock { known.filter(\.extended) } }

    /// The one that'd be used if none was chosen.
    public func best(for m: AmigaModel) -> ROM? {
        let l = kickstarts.filter { !$0.isBuiltIn }
        for v in m.kickstarts {
            let c = l.filter { $0.version == v }
            if let r = c.first(where: { $0.models.contains(m.name) }) ?? c.first { return r }
        }
        return aros
    }
    public func rom(for s: MachineSetup) -> ROM? { s.rom.isEmpty ? best(for: s.info) : kickstarts.first { $0.id == s.rom } }
    public enum Room: Sendable { case enough, tight, tooLittle }
    /// Whether there's memory enough for AROS, which wants more than a Kickstart does.
    public func room(for s: MachineSetup) -> Room {
        guard rom(for: s)?.isBuiltIn == true else { return .enough }
        let others = s.slow + s.fast + s.fast32 + s.zorro3
        if s.chip < 512 || s.chip + others < 1024 { return .tooLittle }
        return others >= 512 || s.chip >= 2048 ? .enough : .tight
    }
    func choose(_ s: MachineSetup) -> (rom: URL, extended: URL?)? {
        // (An agent can give a path.)
        if s.rom.hasPrefix("/") { return (URL(fileURLWithPath: s.rom), nil) }
        guard let r = rom(for: s) else { return nil }
        if r.isBuiltIn { return (r.url, arosExtended) }
        return (r.url, extended.first { $0.models.contains(s.model) }?.url)
    }

    /// What came of adding some.
    public struct Report: Sendable {
        public struct Found: Identifiable, Sendable { public let id: String, name: String, origin: String, had: Bool, known: Bool, sound: Bool }
        public struct Rejected: Identifiable, Sendable { public let name: String, why: String; public var id: String { name + why } }
        public var found: [Found] = [], rejected: [Rejected] = [], key = false
        public var summary: String {
            let new = found.filter { !$0.had }.count
            if found.isEmpty { return key ? "Added the key, but no ROMs were with it" : "No ROMs found" }
            if new == 0 { return found.count == 1 ? "You already have this ROM" : "You already have these ROMs" }
            return new == 1 ? "Added 1 ROM" : "Added \(new) ROMs"
        }
    }
    /// Finds ROMs in files, folders and archives, and copies them in.
    public func add(_ urls: [URL]) -> Report {
        var r = Report()
        do {
            let d = try Amiga.command("add_roms", ["paths": urls.map(\.path), "folder": folder.path]) as? [String: Any] ?? [:]
            r.key = d["key"] as? Bool ?? false
            r.found = (d["found"] as? [[String: Any]] ?? []).map { f in
                Report.Found(id: f["file"] as? String ?? "", name: f["name"] as? String ?? "", origin: f["origin"] as? String ?? "", had: f["had"] as? Bool ?? false, known: f["known"] as? Bool ?? false, sound: f["sound"] as? Bool ?? false)
            }
            r.rejected = (d["rejected"] as? [[String: Any]] ?? []).map { Report.Rejected(name: $0["name"] as? String ?? "", why: $0["why"] as? String ?? "") }
        } catch { r.rejected = [Report.Rejected(name: "They couldn’t be added", why: error.localizedDescription)] }
        reload()
        return r
    }
    /// Into the Trash.
    public func remove(_ r: ROM) throws {
        guard !r.isBuiltIn else { return }
        #if os(Linux)
        try Self.trash(r.url)
        #else
        try FileManager.default.trashItem(at: r.url, resultingItemURL: nil)
        #endif
        reload()
    }
    #if os(Linux)
    /// The app says how: Foundation doesn't know where the Trash is here.
    nonisolated(unsafe) public static var trash: (URL) throws -> Void = { try FileManager.default.removeItem(at: $0) }
    #endif
}
