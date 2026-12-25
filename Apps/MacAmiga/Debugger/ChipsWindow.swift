import AmigaKit
import SwiftUI

/// Who can have a clock of memory, as the core numbers them.
struct DMAColour {
    let name: String, title: String, colour: Color, rgb: UInt32
    private init(_ n: String, _ t: String, _ rgb: UInt32) {
        (name, title, colour) = (n, t, MacAmiga.colour(Int(rgb)))
        self.rgb = 0xFF00_0000 | (rgb & 0xFF) << 16 | rgb & 0xFF00 | rgb >> 16
    }
    static let all = [DMAColour("free", "Free", 0x1C1F26), .init("refresh", "Refresh", 0x8A8F99), .init("disk", "Disc", 0xE8E8E8), .init("audio", "Sound", 0xF06AB8), .init("bitplanes", "Bitplanes", 0x3F8CF0),
                      .init("sprites", "Sprites", 0xA86BF0), .init("copper", "Copper", 0xF5C431), .init("blitter", "Blitter", 0x36B56A), .init("cpu", "Processor", 0xEB5A46)]
}

/// The custom chips and the system: the frame clock by clock, the copper's
/// list, the sprites, the sound, every register, and Exec's lists.
struct ChipsWindow: View {
    enum Tab: String, CaseIterable, Identifiable { case raster = "Raster", copper = "Copper", sprites = "Sprites", sound = "Sound", registers = "Registers", system = "System"; var id: Self { self } }
    @State private var machine = Machine.shared
    @State private var tab: Tab
    init(tab: Tab = .raster) { _tab = State(initialValue: tab) }
    private var d: DebuggerModel { machine.debugger }

    var body: some View {
        Group {
            switch tab {
            case .raster: RasterView(d: d)
            case .copper: CopperView(d: d)
            case .sprites: SpritesView(d: d)
            case .sound: SoundView(d: d)
            case .registers: CustomRegistersView(d: d)
            case .system: SystemView(d: d)
            }
        }
        .frame(minWidth: 760, maxWidth: .infinity, minHeight: 480, maxHeight: .infinity)
        .navigationTitle("Chips & System")
        .navigationSubtitle(machine.isOn ? machine.paused ? "Paused" : "Running" : "The Amiga’s off")
        .toolbar { ToolbarItem(placement: .principal) { Picker("Show", selection: $tab) { ForEach(Tab.allCases) { Text($0.rawValue).tag($0) } }.pickerStyle(.segmented) } }
        .onAppear { d.watchers += 1; d.wantsHardware += 1; d.refresh() }
        .onDisappear { d.watchers -= 1; d.wantsHardware -= 1 }
        .disabled(!machine.isOn)
    }
}

/// Asks for something again and again, while it's looked at.
private struct Polling<T: Sendable>: ViewModifier {
    let every: Duration
    let ask: @Sendable (Amiga) throws -> T
    let take: (T) -> Void
    func body(content: Content) -> some View {
        content.task {
            while !Task.isCancelled {
                if let v = try? await Machine.shared.host?.answer(ask) { take(v) }
                try? await Task.sleep(for: every)
            }
        }
    }
}
private extension View {
    func polling<T: Sendable>(_ every: Duration, _ ask: @escaping @Sendable (Amiga) throws -> T, _ take: @escaping (T) -> Void) -> some View { modifier(Polling(every: every, ask: ask, take: take)) }
}

/// The last frame, a dot for each clock, by who had it; over what it made.
private struct RasterView: View {
    let d: DebuggerModel
    @State private var owners: [UInt8] = []
    @State private var image: CGImage?
    @State private var picture: CGImage?
    @State private var mix = 0.65
    @State private var at: (Int, Int)?
    @State private var hidden = 0
    var body: some View {
        HSplitView {
            VStack(spacing: 0) {
                GeometryReader { g in
                    ZStack {
                        if let picture { Image(decorative: picture, scale: 1).resizable() }
                        if let image { Image(decorative: image, scale: 1).resizable().interpolation(.none).opacity(mix) }
                    }
                    .onContinuousHover { p in
                        if case .active(let q) = p, !owners.isEmpty { at = (Int(q.x / g.size.width * 228), Int(q.y / g.size.height * Double(owners.count / 228))) } else { at = nil }
                    }
                }.background(.black)
                HStack {
                    Text(where_).monospacedDigit().foregroundStyle(.secondary)
                    Spacer()
                    Slider(value: $mix, in: 0...1) { Text("Over the picture") }.frame(width: 260)
                }.padding(10)
            }.frame(minWidth: 460, maxWidth: .infinity)
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    ChipGroup("Whose Clock") { ForEach(DMAColour.all, id: \.name) { o in Label { Text(o.title) } icon: { RoundedRectangle(cornerRadius: 3).fill(o.colour).frame(width: 14, height: 14) } } }
                    ChipGroup("Bitplanes") {
                        Text("Hide any, to see what’s on each.").font(.caption).foregroundStyle(.secondary)
                        HStack(spacing: 4) { ForEach(0..<8) { p in mask("\(p + 1)", bit: p, option: "hiddenPlanes") } }
                    }
                    ChipGroup("Sprites") { HStack(spacing: 4) { ForEach(0..<8) { p in mask("\(p)", bit: p + 8, option: "hiddenSprites") } } }
                    Text("Each dot’s one of the 227 clocks in a line, when the chips and the processor take turns at the memory.").font(.callout).foregroundStyle(.secondary)
                }.padding(16)
            }.frame(minWidth: 230, idealWidth: 250, maxWidth: 320)
        }
        .polling(.milliseconds(150), { a in (a.owners(), a.picture(), a.object("options")["hiddenPlanes"] as? Int ?? 0, a.object("options")["hiddenSprites"] as? Int ?? 0) }) { r in
            owners = r.0
            hidden = r.2 | r.3 << 8
            image = CGImage.pixels(r.0.map { $0 == 0 ? 0 : DMAColour.all[min(Int($0), 8)].rgb }, width: 228, height: r.0.count / 228, alpha: true)
            picture = r.1.image
        }
    }
    private var where_: String {
        guard let (x, y) = at, owners.indices.contains(y * 228 + x), x < 228 else { return "Line and clock" }
        return "Line \(y), clock \(x): \(DMAColour.all[min(Int(owners[y * 228 + x]), 8)].title.lowercased())"
    }
    private func mask(_ t: String, bit: Int, option: String) -> some View {
        let off = hidden >> bit & 1 != 0
        return Button { hidden ^= 1 << bit; d.run("options", [option: option == "hiddenPlanes" ? hidden & 255 : hidden >> 8]) } label: {
            Text(t).font(.caption.bold()).frame(width: 22, height: 20).background(off ? Color.primary.opacity(0.08) : Color.accentColor, in: RoundedRectangle(cornerRadius: 4)).foregroundStyle(off ? Color.secondary : .white)
        }.buttonStyle(.plain)
    }
}

private struct CopperView: View {
    let d: DebuggerModel
    struct Line: Identifiable, Sendable { var id: Int, address: UInt32, hex: String, text: String, current: Bool }
    @State private var list = 1
    @State private var lines: [Line] = []
    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Picker("List", selection: $list) { Text("First").tag(1); Text("Second").tag(2) }.pickerStyle(.segmented).fixedSize()
                Spacer()
                Button("Run to Its Next Instruction") { d.step("copper") }
            }.padding(10)
            List(lines) { l in
                HStack(spacing: 14) {
                    Image(systemName: "arrowtriangle.right.fill").opacity(l.current ? 1 : 0).foregroundStyle(.tint)
                    Text(hexa(l.address)).foregroundStyle(.secondary)
                    Text(l.hex).foregroundStyle(.tertiary)
                    Text(l.text).foregroundStyle(l.text.hasPrefix("wait") ? .orange : l.text.hasPrefix("skip") ? .purple : .primary).fontWeight(l.current ? .bold : .regular)
                }
                .font(.system(size: 12, design: .monospaced))
                .contextMenu {
                    Button("Stop When the Copper Gets Here") { d.run("add_breakpoint", ["kind": "copper", "address": l.address]) }
                    Button("Show in Memory") { d.memoryTop = l.address & ~15; Windows.open(.debugger) }
                }
            }
        }
        .polling(.milliseconds(400), { [list] a in
            (a.object("copper", ["list": list])["lines"] as? [JSON] ?? []).enumerated().map { i, l in Line(id: i, address: UInt32(l["address"] as? Int ?? 0), hex: l["hex"] as? String ?? "", text: l["text"] as? String ?? "", current: l["current"] as? Bool ?? false) }
        }) { lines = $0 }
        .id(list)
    }
}

private struct SpritesView: View {
    let d: DebuggerModel
    var body: some View {
        let _ = d.hardwareNumber
        let colours = (d.hardware["display"] as? JSON)?["colours"] as? [Int] ?? []
        ScrollView {
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 220), spacing: 14)], spacing: 14) {
                ForEach(Array((d.hardware["sprites"] as? [JSON] ?? []).enumerated()), id: \.offset) { n, s in
                    VStack(alignment: .leading, spacing: 6) {
                        HStack { Text("Sprite \(n)").font(.headline); Spacer(); if s["attached"] as? Bool == true { Text("attached").font(.caption).foregroundStyle(.purple) } }
                        SpritePicture(pointer: u32(s["picture"]), width: s["width"] as? Int ?? 16, height: (s["bottom"] as? Int ?? 0) - (s["top"] as? Int ?? 0), colours: (0..<4).map { c in let i = 16 + n / 2 * 4 + c; return colours.indices.contains(i) ? colours[i] : 0 }).frame(height: 130).frame(maxWidth: .infinity).background(Color(white: 0.13), in: RoundedRectangle(cornerRadius: 8))
                        ChipRow("Last shown at", "\(s["x"] ?? 0), lines \(s["top"] ?? 0) to \(s["bottom"] ?? 0)")
                        ChipRow("Picture at", "$\(hexa(u32(s["picture"])))")
                    }.padding(12).background(.quaternary.opacity(0.4), in: RoundedRectangle(cornerRadius: 12))
                }
            }.padding(16)
        }
    }
}
/// What a sprite's data looks like.
private struct SpritePicture: View {
    let pointer: UInt32, width: Int, height: Int, colours: [Int]
    @State private var image: CGImage?
    var body: some View {
        ZStack { if let image { Image(decorative: image, scale: 1).resizable().interpolation(.none).aspectRatio(Double(width) / Double(max(1, height)), contentMode: .fit).padding(8) } else { Text("Nothing").foregroundStyle(.tertiary) } }
            .task(id: "\(pointer) \(width) \(height) \(colours)") {
                let (at, w, h, c) = (pointer, width, height, colours)
                guard h > 0, h < 600 else { image = nil; return }
                image = try? await Machine.shared.host?.answer { a -> CGImage? in
                    // Each line's one plane's words, and then the other's.
                    let across = w / 8, data = a.peek(at, h * across * 2)
                    let rgb = c.map { v in 0xFF00_0000 | UInt32(v & 0xFF) << 16 | UInt32(v & 0xFF00) | UInt32(v >> 16 & 0xFF) }
                    var px = [UInt32](repeating: 0, count: w * h)
                    for y in 0..<h {
                        for x in 0..<w {
                            let i = y * across * 2 + x / 8, s = 7 - (x & 7), v = Int(data[i] >> s & 1) | Int(data[i + across] >> s & 1) << 1
                            if v > 0 { px[y * w + x] = rgb[v] }
                        }
                    }
                    return CGImage.pixels(px, width: w, height: h, alpha: true)
                }
            }
    }
}

private struct SoundView: View {
    let d: DebuggerModel
    @State private var scope: [Int8] = []
    var body: some View {
        let _ = d.hardwareNumber
        let audio = d.hardware["audio"] as? [JSON] ?? []
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                HStack { ChipGroup("Channels") { SoundChannels(d: d, audio: audio) }.frame(maxWidth: 420); Spacer(); Text(d.hardware["filter"] as? Bool == true ? "The filter’s on" : "The filter’s off").foregroundStyle(.secondary) }
                ForEach(Array(audio.enumerated()), id: \.offset) { n, v in
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Channel \(n): $\(hexa(u32(v["location"]))), \((v["length"] as? Int ?? 0) * 2) bytes, period \(v["period"] ?? 0), volume \(v["volume"] ?? 0)").font(.callout).monospacedDigit()
                        Canvas { g, size in
                            guard scope.count == 4 * Amiga.scopeLength else { return }
                            var p = Path()
                            let s = scope[(n * Amiga.scopeLength)..<((n + 1) * Amiga.scopeLength)]
                            for (i, y) in s.enumerated() {
                                let q = CGPoint(x: Double(i) / Double(Amiga.scopeLength) * size.width, y: size.height / 2 - Double(y) / 128 * size.height / 2)
                                if i == 0 { p.move(to: q) } else { p.addLine(to: q) }
                            }
                            g.stroke(p, with: .color(.green), lineWidth: 1.2)
                        }.frame(height: 84).background(Color(white: 0.08), in: RoundedRectangle(cornerRadius: 8))
                    }
                }
            }.padding(16)
        }
        .polling(.milliseconds(40), { $0.scope() }) { scope = $0 }
    }
}

private struct CustomRegistersView: View {
    let d: DebuggerModel
    @State private var all: [DebuggerModel.Custom] = []
    @State private var changed: Set<UInt32> = []
    @State private var search = ""
    var body: some View {
        ScrollView {
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 170), spacing: 10)], alignment: .leading, spacing: 3) {
                ForEach(all.filter { search.isEmpty || $0.name.localizedCaseInsensitiveContains(search) }) { r in
                    HStack {
                        Text(String(format: "%03X", r.address & 0xFFF)).foregroundStyle(.tertiary)
                        Text(r.name).foregroundStyle(.secondary)
                        Spacer(minLength: 4)
                        Text(String(format: "%04X", r.value)).foregroundStyle(changed.contains(r.address) ? .red : .primary)
                    }
                    .font(.system(size: 12, design: .monospaced))
                    .contextMenu { Button("Stop When It’s Written") { d.run("add_breakpoint", ["kind": "write", "address": r.address, "length": 2]) } }
                }
            }.padding(16)
        }
        .searchable(text: $search, prompt: "Find a register")
        .polling(.milliseconds(300), { a in a.list("custom_registers").map { DebuggerModel.Custom(name: $0["name"] as? String ?? "", address: UInt32($0["address"] as? Int ?? 0), value: UInt32($0["value"] as? Int ?? 0)) } }) { new in
            let was = Dictionary(all.map { ($0.address, $0.value) }, uniquingKeysWith: { a, _ in a })
            changed = Set(new.filter { was[$0.address] != nil && was[$0.address] != $0.value }.map(\.address))
            all = new
        }
    }
}

/// What Exec knows about: tasks, libraries, devices, resources and memory.
private struct SystemView: View {
    let d: DebuggerModel
    enum Part: String, CaseIterable, Identifiable { case tasks = "Tasks", libraries = "Libraries", devices = "Devices", resources = "Resources", memory = "Memory"; var id: Self { self } }
    struct Row: Identifiable, Sendable { var id: Int, address: UInt32, name: String, detail: String, more: String }
    @State private var part = Part.tasks
    @State private var rows: [Row] = []
    @State private var problem: String?
    var body: some View {
        VStack(spacing: 0) {
            Picker("Show", selection: $part) { ForEach(Part.allCases) { Text($0.rawValue).tag($0) } }.pickerStyle(.segmented).labelsHidden().padding(10)
            Table(rows) {
                TableColumn("Name", value: \.name)
                TableColumn("At") { r in Text("$\(hexa(r.address))").monospaced().foregroundStyle(.secondary) }.width(90)
                TableColumn("") { r in Text(r.detail) }
                TableColumn(" ") { r in Text(r.more).foregroundStyle(.secondary) }
            }
            .overlay { if rows.isEmpty { ContentUnavailableView("Nothing there", systemImage: "questionmark.folder", description: Text(problem ?? "The system isn’t running: a game may have taken over the machine.")) } }
        }
        .polling(.milliseconds(700), { [part] a in Self.rows(part, try a.command("system") as? JSON ?? [:]) }) { rows = $0 }
        .id(part)
    }
    nonisolated private static func rows(_ p: Part, _ s: JSON) -> [Row] {
        (s[p.rawValue.lowercased()] as? [JSON] ?? []).enumerated().map { i, r in
            let n = r["name"] as? String ?? ""
            switch p {
            case .tasks:
                return Row(id: i, address: UInt32(r["address"] as? Int ?? 0), name: n, detail: "\(r["state"] ?? ""), priority \(r["priority"] ?? 0)", more: r["process"] as? Bool == true ? "process" : "task")
            case .memory:
                let from = r["from"] as? Int ?? 0, to = r["to"] as? Int ?? 0
                return Row(id: i, address: UInt32(from), name: n, detail: "\((to - from) / 1024)K, \((r["free"] as? Int ?? 0) / 1024)K free", more: r["chip"] as? Bool == true ? "chip" : "")
            default:
                return Row(id: i, address: UInt32(r["address"] as? Int ?? 0), name: n, detail: "version \(r["version"] ?? 0).\(r["revision"] ?? 0)", more: "\(r["users"] ?? 0) using it")
            }
        }
    }
}
