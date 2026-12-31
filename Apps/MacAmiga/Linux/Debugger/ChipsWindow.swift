import AmigaKit
import CGtk
import Foundation

/// Who can have a clock of memory, as the core numbers them.
struct DMAColour {
    let name: String, title: String, paint: Paint, rgb: UInt32
    private init(_ n: String, _ t: String, _ rgb: UInt32) {
        (name, title, paint) = (n, t, Paint(Int(rgb)))
        self.rgb = 0xFF00_0000 | (rgb & 0xFF) << 16 | rgb & 0xFF00 | rgb >> 16
    }
    static let all = [DMAColour("free", "Free", 0x1C1F26), .init("refresh", "Refresh", 0x8A8F99), .init("disk", "Disc", 0xE8E8E8), .init("audio", "Sound", 0xF06AB8), .init("bitplanes", "Bitplanes", 0x3F8CF0),
                      .init("sprites", "Sprites", 0xA86BF0), .init("copper", "Copper", 0xF5C431), .init("blitter", "Blitter", 0x36B56A), .init("cpu", "Processor", 0xEB5A46)]
    /// A little square of it.
    @MainActor var key: Widget { DrawingArea(width: 14, height: 14) { c, w, h in c.paint(paint); c.roundedRectangle(0, 0, w, h, radius: 3); c.fill() }.align(vertical: GTK_ALIGN_CENTER) }
}

/// The custom chips and the system: the frame clock by clock, the copper's
/// list, the sprites, the sound, every register, and Exec's lists.
@MainActor
enum ChipsWindow {
    enum Tab: String, CaseIterable { case raster = "Raster", copper = "Copper", sprites = "Sprites", sound = "Sound", registers = "Registers", system = "System" }
    private static var m: Machine { .shared }
    private static var d: DebuggerModel { m.debugger }

    static func make() -> Window { make(.raster) }
    static func make(_ tab: Tab) -> Window {
        let pages: [(String, Widget)] = Tab.allCases.map { t in
            let w: Widget = switch t {
            case .raster: RasterView().widget
            case .copper: CopperView().widget
            case .sprites: SpritesView().widget
            case .sound: sound()
            case .registers: RegistersView().widget
            case .system: SystemView().widget
            }
            return (t.rawValue, w)
        }
        let tabs = Tabs(pages, selected: Tab.allCases.firstIndex(of: tab)!), title = WindowTitle("Chips & System")
        let w = toolWindow("Chips & System", 1000, 660, header: HeaderBar(title: title).start(tabs.group), tabs.stack)
        w.minimumSize(width: 860, height: 480)
        w.track { title.subtitle = m.isOn ? m.paused ? "Paused" : "Running" : "The Amiga’s off"; tabs.stack.isEnabled = m.isOn }
        d.watchers += 1
        d.wantsHardware += 1
        d.refresh()
        w.onDestroy { d.watchers -= 1; d.wantsHardware -= 1 }
        return w
    }

    /// The hardware, whenever there's more of it.
    static func follow(_ w: Widget, _ show: @escaping @MainActor (JSON) -> Void) { w.track { _ = d.hardwareNumber; show(d.hardware) } }
    static func part(_ h: JSON, _ k: String) -> JSON { h[k] as? JSON ?? [:] }
    static func yes(_ v: Any?) -> Bool { v as? Bool ?? false }

    // MARK: At the debugger's side

    static func little() -> Widget {
        let beamFacts = FactsView(), on = FactsView(), display = FactsView(), copper = FactsView(), below = FactsView()
        var colours: [Int] = [], use: [String: Double] = [:]
        let palette = DrawingArea(height: 34) { c, w, h in
            let across = 16, each = w / Double(across), rows = max(1, (colours.count + across - 1) / across), down = h / Double(rows)
            for (n, v) in colours.enumerated() { c.paint(Paint(v)); c.roundedRectangle(Double(n % across) * each + 1, Double(n / across) * down + 1, each - 2, down - 2, radius: 2); c.fill() }
        }.accessibleLabel("The palette")
        let bars = DMAColour.all.dropFirst().map { o -> (DMAColour, DrawingArea, Label) in
            (o, DrawingArea(height: 9) { c, w, h in c.paint(o.paint); c.roundedRectangle(0, 0, max(1, w * min(1, use[o.name] ?? 0)), h, radius: 2); c.fill() }.expand(horizontal: true).align(vertical: GTK_ALIGN_CENTER), Label("", style: "numeric").widthChars(6).xalign(1))
        }
        let box = Box(.vertical, spacing: 16) {
            Button("All the Chips and the System…").action("app.chips").align(horizontal: GTK_ALIGN_START)
            beamFacts.box
            Box(.vertical, spacing: 5) {
                Label("Who Had the Memory", style: "heading").xalign(0)
                for (o, bar, much) in bars { Box(.horizontal, spacing: 8) { Label(o.title, style: "dim-label").widthChars(9).xalign(0); bar; much } }
                on.box
            }
            Box(.vertical, spacing: 5) { display.box; palette }
            copper.box
            Box(.vertical, spacing: 5) { Label("Sound", style: "heading").xalign(0); voices(compact: true) }
            below.box
        }
        follow(box) { h in
            let beam = part(h, "beam"), dma = part(h, "dma"), cop = part(h, "copper"), show = part(h, "display"), blt = part(h, "blitter"), irq = part(h, "interrupts")
            beamFacts.show([Facts("The Beam", [("Line, clock", "\(beam["v"] ?? 0), \(beam["h"] ?? 0)"), ("Frame", "\(beam["frame"] ?? 0), \(beam["lines"] ?? 0) lines")])])
            use = dma["use"] as? [String: Double] ?? [:]
            for (o, bar, much) in bars { bar.queueDraw(); much.text = "\(((use[o.name] ?? 0) * 100).formatted(.number.precision(.fractionLength(1))))%" }
            on.show([Facts("", [("Switched on", (dma["on"] as? [String] ?? []).joined(separator: " "))])])
            display.show([Facts("Display", [("Planes", "\(show["planes"] ?? 0), \(show["resolution"] ?? "") \(show["mode"] ?? "")\(yes(show["interlaced"]) ? ", interlaced" : "")"),
                                            ("Fetches", "\(show["fetchStart"] ?? 0) to \(show["fetchStop"] ?? 0)"), ("Modulos", "\(show["modulo1"] ?? 0), \(show["modulo2"] ?? 0)")])])
            colours = show["colours"] as? [Int] ?? []
            palette.contentSize(height: Int32(max(1, (colours.count + 15) / 16)) * (colours.count > 64 ? 9 : 17))
            palette.queueDraw()
            copper.show([Facts("Copper", [("At", "$\(hexa(u32(cop["at"]))), \((cop["state"] as? String ?? "").lowercased())"), ("Lists", "$\(hexa(u32(cop["list1"]))), $\(hexa(u32(cop["list2"])))")])])
            let cia = { (k: String, title: String) -> Facts in
                let c = part(h, k)
                return Facts(title, [("Ports", String(format: "$%02X $%02X", u32(c["pra"]), u32(c["prb"]))), ("Timers", "\(c["timerA"] ?? 0), \(c["timerB"] ?? 0)"), ("Counter", "\(c["tod"] ?? 0)")])
            }
            below.show([
                Facts("Blitter", [("Now", yes(blt["busy"]) ? "busy" : "idle"), ("Size", "\(blt["width"] ?? 0) words × \(blt["height"] ?? 0)"), ("This frame", "\(blt["blits"] ?? 0) blits, \(blt["words"] ?? 0) words"),
                                  ("Controls", String(format: "$%04X $%04X", u32(blt["bltcon0"]), u32(blt["bltcon1"])))]),
                Facts("Interrupts", [("Enabled", (irq["enabled"] as? [String] ?? []).joined(separator: " ")), ("Wanted", (irq["requested"] as? [String] ?? []).joined(separator: " ")),
                                     ("Level", "\(irq["level"] ?? 0)\(irq["master"] as? Bool == false ? ", all off" : "")")]),
                cia("ciaA", "CIA A: Keyboard and Ports"), cia("ciaB", "CIA B: Drives and Serial"),
                Facts("Drives", (h["floppies"] as? [JSON] ?? []).enumerated().map { n, v in yes(v["fitted"]) ? (Machine.drive(n), "\(yes(v["disc"]) ? "cylinder \(v["cylinder"] ?? 0)" : "empty")\(yes(v["motor"]) ? ", turning" : "")") : nil }),
            ])
        }
        box.onMap { d.wantsHardware += 1; d.refresh() }
        box.onUnmap { d.wantsHardware -= 1 }
        return ScrolledWindow(box.margin(14), horizontal: GTK_POLICY_NEVER)
    }

    // MARK: Sound

    /// The four channels, to look at and to silence.
    static func voices(compact: Bool) -> Widget {
        let row = Box(.horizontal, spacing: compact ? 5 : 14).homogeneous()
        var bars: [(area: DrawingArea, name: Label, about: Label, button: Button)] = [], now: [(level: Double, muted: Bool)] = []
        follow(row) { h in
            let audio = h["audio"] as? [JSON] ?? []
            now = audio.map { (yes($0["on"]) ? Double($0["volume"] as? Int ?? 0) / 64 : 0, yes($0["muted"])) }
            if now.count != bars.count {
                row.removeAll()
                bars = now.indices.map { n in
                    let area = DrawingArea(width: 40, height: compact ? 40 : 80) { c, w, h in
                        guard now.indices.contains(n) else { return }
                        c.color(0.5, 0.5, 0.5, 0.2); c.roundedRectangle(0, 0, w, h, radius: 4); c.fill()
                        let up = h * min(1, now[n].level)
                        if up > 0 { if now[n].muted { c.color(0.5, 0.5, 0.5) } else { c.paint(Look.green) }; c.roundedRectangle(0, h - up, w, up, radius: min(4, up / 2)); c.fill() }
                    }
                    let name = Label("\(n) \([0, 3].contains(n) ? "left" : "right")", style: "caption-heading"), about = Label("", style: "caption", "dim-label", "numeric").ellipsize()
                    let b = Button(child: Box(.vertical, spacing: 3) { area; name; about }) { d.run("options", ["mutedChannels": now.enumerated().reduce(0) { $0 | ($1.element.muted ? 1 << $1.offset : 0) } ^ 1 << n]) }.style("flat")
                    row.append(b)
                    return (area, name, about, b)
                }
            }
            for ((n, b), v) in zip(bars.enumerated(), audio) {
                b.area.queueDraw()
                b.about.text = yes(v["on"]) ? "\(Int(v["hertz"] as? Double ?? 0)) Hz" : "off"
                b.name.setStyle("off", now[n].muted)
                b.button.accessibleLabel("Channel \(n)\(now[n].muted ? ", silenced" : "")").tooltip("From $\(hexa(u32(v["location"]))), \((v["length"] as? Int ?? 0) * 2) bytes")
            }
        }
        return Box(.vertical, spacing: 6) { Label("Click a channel to silence it.", style: "caption", "dim-label").xalign(0); row }
    }

    private static func sound() -> Widget {
        let filter = Label("", style: "dim-label").align(vertical: GTK_ALIGN_START), titles = (0..<4).map { _ in Label("", style: "numeric").xalign(0) }
        var scope: [Int8] = []
        let waves = (0..<4).map { n in
            DrawingArea(height: 84) { c, w, h in
                c.color(0.08, 0.08, 0.08); c.roundedRectangle(0, 0, w, h, radius: 8); c.fill()
                guard scope.count == 4 * Amiga.scopeLength else { return }
                for i in 0..<Amiga.scopeLength {
                    let x = Double(i) / Double(Amiga.scopeLength) * w, y = h / 2 - Double(scope[n * Amiga.scopeLength + i]) / 128 * h / 2
                    if i == 0 { c.move(x, y) } else { c.line(x, y) }
                }
                c.paint(Paint(0.3, 0.85, 0.4))
                c.stroke(width: 1.2)
            }
        }
        let traces = zip(titles, waves).map { t, w in Box(.vertical, spacing: 4) { t; w } }
        let b = Box(.vertical, spacing: 14) {
            Box(.horizontal, spacing: 30) {
                Box(.vertical, spacing: 5) { Label("Channels", style: "heading").xalign(0); voices(compact: false) }.size(width: 420)
                Spacer()
                filter
            }.expand(vertical: false)
            traces
        }
        follow(b) { h in
            filter.text = yes(h["filter"]) ? "The filter’s on" : "The filter’s off"
            for (n, v) in (h["audio"] as? [JSON] ?? []).prefix(4).enumerated() { titles[n].text = "Channel \(n): $\(hexa(u32(v["location"]))), \((v["length"] as? Int ?? 0) * 2) bytes, period \(v["period"] ?? 0), volume \(v["volume"] ?? 0)" }
        }
        poll(b, { 40 }, { { $0.scope() } }) { (v: [Int8]) in scope = v; waves.forEach { $0.queueDraw() } }
        return ScrolledWindow(b.margin(20), horizontal: GTK_POLICY_NEVER)
    }
}

/// The last frame, a dot for each clock, by who had it; over what it made.
@MainActor
private final class RasterView {
    struct Shot: Sendable { var owners: [UInt8] = [], image: CGImage?, picture: CGImage?, planes = 0, sprites = 0 }
    private var shot = Shot(), image: PlatformImage?, picture: PlatformImage?, mix = 0.65, at: (x: Int, y: Int)?
    private let spot = Label("Line and clock", style: "dim-label", "numeric").xalign(0).ellipsize()
    private(set) var widget: Widget!

    init() {
        let area = DrawingArea { [unowned self] c, w, h in
            if let picture { c.image(picture, x: 0, y: 0, width: w, height: h) }
            guard let image else { return }
            cairo_push_group(c.context)
            c.image(image, x: 0, y: 0, width: w, height: h, smooth: false)
            cairo_pop_group_to_source(c.context)
            cairo_paint_with_alpha(c.context, mix)
        }.expand()
        let motion = MotionController()
        motion.onMotion { [unowned self] x, y in
            at = shot.owners.isEmpty ? nil : (Int(x / Double(area.width) * 228), Int(y / Double(area.height) * Double(shot.owners.count / 228)))
            say()
        }
        motion.onLeave { [unowned self] in at = nil; say() }
        area.add(motion)
        let slider = Scale(value: 0.65, range: 0...1, step: 0.05) { [unowned self] in mix = $0; area.queueDraw() }.drawValue(false).size(width: 200).accessibleLabel("Over the picture")
        func masks(_ first: Int, _ option: String, _ which: ReferenceWritableKeyPath<RasterView, Int>) -> [ToggleButton] {
            (0..<8).map { n in
                ToggleButton("\(n + first)", isOn: true) { [unowned self] on in
                    guard on == (self[keyPath: which] >> n & 1 != 0) else { return }
                    self[keyPath: which] ^= 1 << n
                    Machine.shared.debugger.run("options", [option: self[keyPath: which]])
                }.style("tight")
            }
        }
        let planes = masks(1, "hiddenPlanes", \.shot.planes), sprites = masks(0, "hiddenSprites", \.shot.sprites)
        let side = Box(.vertical, spacing: 16) {
            Box(.vertical, spacing: 5) { Label("Whose Clock", style: "heading").xalign(0); for o in DMAColour.all { Box(.horizontal, spacing: 8) { o.key; Label(o.title).xalign(0) } } }
            Box(.vertical, spacing: 5) {
                Label("Bitplanes", style: "heading").xalign(0)
                Label("Hide any, to see what’s on each.", style: "caption", "dim-label").xalign(0).wrap()
                Box(.horizontal) { planes }.linked()
            }
            Box(.vertical, spacing: 5) { Label("Sprites", style: "heading").xalign(0); Box(.horizontal) { sprites }.linked() }
            Label("Each dot’s one of the 227 clocks in a line, when the chips and the processor take turns at the memory.", style: "dim-label").xalign(0).wrap()
        }.margin(16)
        let left = Box(.vertical) { area.style("screen"); Box(.horizontal, spacing: 10) { spot.expand(horizontal: true); Label("Over the picture", style: "dim-label"); slider }.margin(10) }
        widget = Paned(.horizontal, start: left, end: ScrolledWindow(side, horizontal: GTK_POLICY_NEVER).size(width: 280), position: 700).resizes(start: true, end: false).keep(self)
        poll(widget, { 150 }, { { a in
            let o = a.owners(), v = a.object("options")
            return Shot(owners: o, image: CGImage.pixels(o.map { $0 == 0 ? 0 : DMAColour.all[min(Int($0), 8)].rgb }, width: 228, height: o.count / 228, alpha: true), picture: a.picture().image,
                        planes: v["hiddenPlanes"] as? Int ?? 0, sprites: v["hiddenSprites"] as? Int ?? 0)
        } }) { [unowned self] (s: Shot) in
            shot = s
            (image, picture) = (s.image.map { PlatformImage($0) }, s.picture.map { PlatformImage($0) })
            for (l, hidden) in [(planes, s.planes), (sprites, s.sprites)] { for (n, b) in l.enumerated() { let on = hidden >> n & 1 == 0; if b.isOn != on { b.isOn = on } } }
            say()
            area.queueDraw()
        }
    }
    private func say() {
        guard let at, at.x < 228, shot.owners.indices.contains(at.y * 228 + at.x) else { return spot.text = "Line and clock" }
        spot.text = "Line \(at.y), clock \(at.x): \(DMAColour.all[min(Int(shot.owners[at.y * 228 + at.x]), 8)].title.lowercased())"
    }
}

@MainActor
private final class CopperView {
    struct Line: Equatable, Sendable { var address: UInt32, hex: String, text: String, current: Bool }
    private var list = 1, lines: [Line] = []
    private(set) var widget: Widget!
    init() {
        let table = Table()
        table.column("", width: 30) { [unowned self] in lines[$0].current ? "▶" : "" }
        table.column("At", width: 90, monospace: true) { [unowned self] in hexa(lines[$0].address) }
        table.column("Words", width: 100, monospace: true) { [unowned self] in lines[$0].hex }
        table.column("Instruction", expand: true, monospace: true) { [unowned self] in lines[$0].text }
        table.onContextClick { [unowned self] x, y in
            guard let i = table.selectedRows.first, lines.indices.contains(i) else { return }
            let l = lines[i], d = Machine.shared.debugger
            contextMenu(table, x, y, [("Stop When the Copper Gets Here", { d.run("add_breakpoint", ["kind": "copper", "address": l.address]) }), ("Show in Memory", { d.memoryTop = l.address & ~15; Windows.open(.debugger) })])
        }
        let which = ToggleGroup(["First", "Second"]) { [unowned self] in list = $0 + 1; lines = []; table.reload(count: 0) }
        widget = Box(.vertical) {
            Box(.horizontal, spacing: 10) { which; Spacer(); Button("Run to Its Next Instruction") { Machine.shared.debugger.step("copper") } }.expand(vertical: false).margin(10)
            ScrolledWindow(table).expand()
        }.keep(self)
        poll(widget, { 400 }, { [unowned self] in
            let list = list
            return { a in (list, (a.object("copper", ["list": list])["lines"] as? [JSON] ?? []).map { l in Line(address: UInt32(l["address"] as? Int ?? 0), hex: l["hex"] as? String ?? "", text: l["text"] as? String ?? "", current: l["current"] as? Bool ?? false) }) }
        }) { [unowned self] (which: Int, l: [Line]) in
            guard which == list, l != lines else { return }
            let count = lines.count
            lines = l
            if count == l.count { table.refresh() } else { table.reload(count: l.count) }
        }
    }
}

/// The eight sprites, as they were last shown.
@MainActor
private final class SpritesView {
    struct Sprite: Equatable, Sendable { var picture: UInt32, width: Int, height: Int, colours: [Int], attached: Bool, x: Int, top: Int, bottom: Int }
    private(set) var widget: Widget!
    init() {
        var pictures = [PlatformImage?](repeating: nil, count: 8), asked = [Sprite?](repeating: nil, count: 8)
        let facts = (0..<8).map { _ in FactsView() }, attached = (0..<8).map { _ in Label("attached", style: "caption", "accent").visible(false) }
        let areas = (0..<8).map { n in
            DrawingArea(width: 200, height: 130) { c, w, h in
                c.color(0.13, 0.13, 0.13); c.roundedRectangle(0, 0, w, h, radius: 8); c.fill()
                guard let p = pictures[n] else {
                    c.color(0.6, 0.6, 0.6)
                    _ = c.text("Nothing", x: w / 2 - c.measure("Nothing", font: "Sans 13px").width / 2, y: h / 2 - 9, font: "Sans 13px")
                    return
                }
                let k = min((w - 16) / Double(p.width), (h - 16) / Double(p.height)), pw = Double(p.width) * k, ph = Double(p.height) * k
                c.image(p, x: (w - pw) / 2, y: (h - ph) / 2, width: pw, height: ph, smooth: false)
            }
        }
        let wall = FlowBox(spacing: 14, minColumns: 2, maxColumns: 4)
        gtk_flow_box_set_homogeneous(cast(wall.widget), 1)
        wall.set((0..<8).map { n in
            Box(.vertical, spacing: 6) { Box(.horizontal) { Label("Sprite \(n)", style: "heading").xalign(0).expand(horizontal: true); attached[n] }; areas[n]; facts[n].box }.margin(12).wrapped("card")
        })
        widget = ScrolledWindow(wall.margin(16).align(vertical: GTK_ALIGN_START), horizontal: GTK_POLICY_NEVER).keep(self)
        ChipsWindow.follow(widget) { h in
            let colours = ChipsWindow.part(h, "display")["colours"] as? [Int] ?? []
            for (n, v) in (h["sprites"] as? [JSON] ?? []).prefix(8).enumerated() {
                let top = v["top"] as? Int ?? 0, bottom = v["bottom"] as? Int ?? 0
                let s = Sprite(picture: u32(v["picture"]), width: v["width"] as? Int ?? 16, height: bottom - top, colours: (0..<4).map { c in let i = 16 + n / 2 * 4 + c; return colours.indices.contains(i) ? colours[i] : 0 },
                               attached: ChipsWindow.yes(v["attached"]), x: v["x"] as? Int ?? 0, top: top, bottom: bottom)
                attached[n].isVisible = s.attached
                facts[n].show([Facts("", [("Last shown at", "\(s.x), lines \(s.top) to \(s.bottom)"), ("Picture at", "$\(hexa(s.picture))")])])
                guard s != asked[n] else { continue }
                asked[n] = s
                Task { @MainActor in
                    let i = s.height > 0 && s.height < 600 && s.width > 0 ? (try? await Machine.shared.host?.answer { Self.draw(s, $0) }) ?? nil : nil
                    // (It may have moved on since.)
                    guard asked[n] == s else { return }
                    pictures[n] = i.map { PlatformImage($0) }
                    areas[n].queueDraw()
                }
            }
        }
    }
    /// What a sprite's data looks like.
    nonisolated private static func draw(_ s: Sprite, _ a: Amiga) -> CGImage? {
        // Each line's one plane's words, and then the other's.
        let (w, h) = (s.width, s.height), across = w / 8, data = a.peek(s.picture, h * across * 2)
        let rgb = s.colours.map { v in 0xFF00_0000 | UInt32(v & 0xFF) << 16 | UInt32(v & 0xFF00) | UInt32(v >> 16 & 0xFF) }
        var px = [UInt32](repeating: 0, count: w * h)
        for y in 0..<h {
            for x in 0..<w {
                let i = y * across * 2 + x / 8, b = 7 - (x & 7), v = Int(data[i] >> b & 1) | Int(data[i + across] >> b & 1) << 1
                if v > 0 { px[y * w + x] = rgb[v] }
            }
        }
        return CGImage.pixels(px, width: w, height: h, alpha: true)
    }
}

@MainActor
private final class RegistersView {
    private var all: [DebuggerModel.Custom] = [], search = ""
    private var shown: [String] = [], values: [UInt32: Label] = [:]
    private(set) var widget: Widget!
    init() {
        let wall = FlowBox(spacing: 3, minColumns: 2, maxColumns: 6)
        gtk_flow_box_set_homogeneous(cast(wall.widget), 1)
        let find = SearchEntry(placeholder: "Find a register") { [unowned self] in search = $0; fill(wall) }
        widget = Box(.vertical) { find.margin(10); ScrolledWindow(wall.margin(horizontal: 16, vertical: 6).align(vertical: GTK_ALIGN_START), horizontal: GTK_POLICY_NEVER).expand() }.keep(self)
        poll(widget, { 300 }, { { a in a.list("custom_registers").map { DebuggerModel.Custom(name: $0["name"] as? String ?? "", address: UInt32($0["address"] as? Int ?? 0), value: UInt32($0["value"] as? Int ?? 0)) } } }) { [unowned self] (new: [DebuggerModel.Custom]) in
            let was = Dictionary(all.map { ($0.address, $0.value) }, uniquingKeysWith: { a, _ in a })
            all = new
            fill(wall)
            for r in new { values[r.address]?.setStyle("changed", was[r.address].map { $0 != r.value } ?? false) }
        }
    }
    private func fill(_ wall: FlowBox) {
        let l = all.filter { search.isEmpty || $0.name.localizedCaseInsensitiveContains(search) }, names = l.map { "\($0.address) \($0.name)" }
        if names != shown {
            (shown, values) = (names, [:])
            wall.set(l.map { r in
                let v = Label("", style: "mono"), row = Box(.horizontal, spacing: 8) { Label(String(format: "%03X", r.address & 0xFFF), style: "mono", "dim-label"); Label(r.name, style: "mono", "dim-label").xalign(0).ellipsize().expand(horizontal: true); v }.size(width: 170)
                row.onContextClick { x, y in contextMenu(row, x, y, [("Stop When It’s Written", { Machine.shared.debugger.run("add_breakpoint", ["kind": "write", "address": r.address, "length": 2]) })]) }
                values[r.address] = v
                return row
            })
        }
        for r in l { values[r.address]?.text = String(format: "%04X", r.value) }
    }
}

/// What Exec knows about: tasks, libraries, devices, resources and memory.
@MainActor
private final class SystemView {
    enum Part: String, CaseIterable { case tasks = "Tasks", libraries = "Libraries", devices = "Devices", resources = "Resources", memory = "Memory" }
    struct Row: Equatable, Sendable { var address: UInt32, name: String, detail: String, more: String }
    private var part = Part.tasks, rows: [Row] = []
    private(set) var widget: Widget!
    init() {
        let table = Table(), none = StatusPage(icon: "folder-symbolic", title: "Nothing there", description: "The system isn’t running: a game may have taken over the machine.").compact().canTarget(false)
        table.column("Name", width: 240) { [unowned self] in rows[$0].name }
        table.column("At", width: 110, monospace: true) { [unowned self] in "$\(hexa(rows[$0].address))" }
        table.column("", expand: true) { [unowned self] in rows[$0].detail }
        table.column(" ", expand: true) { [unowned self] in rows[$0].more }
        func take(_ r: [Row]) {
            if r != rows { rows = r; table.reload(count: r.count) }
            none.isVisible = r.isEmpty
        }
        let which = ToggleGroup(Part.allCases.map(\.rawValue)) { [unowned self] in part = Part.allCases[$0]; take([]) }
        widget = Box(.vertical) { which.align(horizontal: GTK_ALIGN_CENTER).margin(10); Overlay(ScrolledWindow(table).expand()) { none } }.keep(self)
        take([])
        poll(widget, { 700 }, { [unowned self] in
            let p = part
            return { a -> (Part, [Row]) in (p, Self.rows(p, try a.command("system") as? JSON ?? [:])) }
        }) { [unowned self] (p: Part, r: [Row]) in
            // (Something else may have been asked for since.)
            if p == part { take(r) }
        }
    }
    nonisolated private static func rows(_ p: Part, _ s: JSON) -> [Row] {
        (s[p.rawValue.lowercased()] as? [JSON] ?? []).map { r in
            let n = r["name"] as? String ?? ""
            switch p {
            case .tasks: return Row(address: u32(r["address"]), name: n, detail: "\(r["state"] ?? ""), priority \(r["priority"] ?? 0)", more: r["process"] as? Bool == true ? "process" : "task")
            case .memory:
                let from = r["from"] as? Int ?? 0, to = r["to"] as? Int ?? 0
                return Row(address: u32(from), name: n, detail: "\((to - from) / 1024)K, \((r["free"] as? Int ?? 0) / 1024)K free", more: r["chip"] as? Bool == true ? "chip" : "")
            default: return Row(address: u32(r["address"]), name: n, detail: "version \(r["version"] ?? 0).\(r["revision"] ?? 0)", more: "\(r["users"] ?? 0) using it")
            }
        }
    }
}
