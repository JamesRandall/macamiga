import AmigaKit
import CGtk
import Foundation

/// Memory as pictures: find the bobs, fonts and screens in a game.
@MainActor
enum GraphicsWindow {
    static func make() -> Window { GraphicsView().window }
}

@MainActor
private final class GraphicsView {
    enum Layout: String, CaseIterable { case planes = "One after another", lines = "Line by line", display = "As it’s shown" }
    private var m: Machine { .shared }
    private var address: UInt32 = 0, planes = 1, across = 40, down = 256, gap = 0, layout = Layout.display, own = true, zoom = 2.0
    /// Where each plane is, when it's what's on the screen.
    private var pointers: [UInt32] = []
    private var over: String?
    private let picture = DotView(), field = EntryRow("Address, symbol or expression", text: "$0"), under = ActionRow("Under the pointer", subtitle: "—")
    private let counts: [SpinRow], layouts: ComboRow
    private(set) var window: Window!

    init() {
        weak var me: GraphicsView?
        counts = [SpinRow("Planes", value: 1, range: 1...8) { me?.planes = Int($0); me?.shape() },
                  SpinRow("Pixels across", value: 320, range: 16...1280, step: 16) { me?.across = Int($0) / 8; me?.shape() },
                  SpinRow("Lines", value: 256, range: 8...1024, step: 8) { me?.down = Int($0) },
                  SpinRow("Bytes between lines", value: 0, range: 0...512, step: 2) { me?.gap = Int($0) }]
        layouts = ComboRow("Planes are", items: Layout.allCases.map(\.rawValue), selected: 2) { me?.layout = Layout.allCases[$0] }
        linux_preferences_combo_row_full_labels(cast(layouts.widget))
        me = self
        picture.zoom = 2
        func move(_ title: String, _ by: @escaping () -> Int, _ back: String, _ on: String) -> ActionRow {
            let row = ActionRow(title)
            for (icon, way, help) in [("go-previous-symbolic", -1, back), ("go-next-symbolic", 1, on)] { row.suffix(Button(icon: icon) { [unowned self] in self.move(way * by()) }.style("flat").tooltip(help).align(vertical: GTK_ALIGN_CENTER)) }
            return row
        }
        let page = PreferencesPage {
            PreferencesGroup {
                ButtonRow("What’s on the Screen") { [unowned self] in screen() }
                field
                move("A page", { [unowned self] in line * down * (layout == .lines ? planes : 1) }, "Back a page", "On a page")
                move("A line", { [unowned self] in line }, "Back a line", "On a line")
                move("A word", { 2 }, "Back a word", "On a word")
            }
            PreferencesGroup { counts[0]; layouts; counts[1]; counts[2]; counts[3]; SwitchRow("The screen’s colours", isOn: true) { me?.own = $0 } }
            PreferencesGroup {
                ActionRow("Zoom").suffix(Scale(value: 2, range: 1...8, step: 0.5) { me?.zoom = $0; me?.shape() }.drawValue(false).size(width: 150).accessibleLabel("Zoom"))
                under
            }
        }
        field.object.on("entry-activated") { me?.go() }
        let left = ScrolledWindow(picture.area.align(horizontal: GTK_ALIGN_CENTER, vertical: GTK_ALIGN_CENTER).margin(16)).expand().style("screen")
        let both = Paned(.horizontal, start: left, end: page.size(width: 310), position: 660).resizes(start: true, end: false).expand()
        window = toolWindow("Graphics", 1000, 660, header: HeaderBar().end(Button(icon: "edit-copy-symbolic") { [unowned self] in if let i = picture.image?.png { Clipboard.setPNG(i) } }.tooltip("Copy the picture")), both)
        window.minimumSize(width: 760, height: 460)
        window.keep(self)
        window.track { [unowned self] in both.isEnabled = m.isOn }
        let motion = MotionController()
        motion.onMotion { [unowned self] x, y in
            over = picture.dot(x, y).map { "$\(hexa(place(0, $0.y) + UInt32($0.x / 8)))" }
            under.subtitle = over ?? "—"
        }
        motion.onLeave { [unowned self] in over = nil; under.subtitle = "—" }
        picture.area.add(motion)
        picture.area.tooltip("Click to copy the address").onClick { [unowned self] _, _, _ in if let over { Clipboard.setText(over) } }
        screen()
        poll(both, { 100 }, { [unowned self] in ask() }) { [unowned self] (i: CGImage?) in if let i { picture.show(i) } }
    }

    /// Hires dots are twice as tall as they're wide.
    private func shape() { picture.shape = across > 60 ? 0.5 : 1; picture.zoom = zoom }
    private func move(_ n: Int) {
        if layout == .display { layouts.selected = 0; layout = .planes }
        address = UInt32(clamping: max(0, Int(address) + n))
        field.text = "$" + hexa(address)
    }
    private func go() {
        let e = field.text
        m.host?.send { s in
            let v = u32(s.object("evaluate", ["expression": e])["value"])
            Task { @MainActor [weak self] in guard let self else { return }; address = v & ~1; if layout == .display { layouts.selected = 0; layout = .planes } }
        }
    }
    /// What the copper's list says the bitplanes are, at the start of the picture.
    private func screen() {
        m.host?.send { s in
            let d = s.object("hardware")["display"] as? JSON ?? [:], c = s.object("copper", ["max": 400])["lines"] as? [JSON] ?? []
            var p = [UInt32](repeating: 0, count: 8), con = 0, modulo = 0, from = d["fetchStart"] as? Int ?? 0x38, to = d["fetchStop"] as? Int ?? 0xD0
            for l in c {
                let w = (l["hex"] as? String ?? "").split(separator: " ").compactMap { UInt32($0, radix: 16) }
                guard w.count == 2 else { continue }
                if w[0] & 1 != 0 { if con >> 12 & 7 != 0 || con & 0x10 != 0 { break }; continue }
                switch w[0] & 0x1FE {
                case 0xE0...0xFE: let i = Int(w[0] & 0x1FE) - 0xE0; p[i / 4] = i & 2 == 0 ? p[i / 4] & 0xFFFF | w[1] << 16 : p[i / 4] & 0xFFFF_0000 | w[1]
                case 0x100: con = Int(w[1])
                case 0x108: modulo = Int(Int16(truncatingIfNeeded: w[1]))
                case 0x92: from = Int(w[1])
                case 0x94: to = Int(w[1])
                default: break
                }
            }
            if con >> 12 & 7 == 0 && con & 0x10 == 0 {
                // (Not set by the copper: where they are now, then.)
                con = d["bplcon0"] as? Int ?? 0
                p = (d["pointers"] as? [Int] ?? []).map { UInt32($0) }
            }
            let n = max(1, con >> 12 & 7 | (con & 0x10) >> 1), hires = con & 0x8000 != 0
            let words = max(1, (to - from) / (hires ? 4 : 8) + (hires ? 2 : 1))
            let (all, gapped) = (Array(p.prefix(n)), modulo)
            Task { @MainActor [weak self] in
                guard let self else { return }
                (planes, across, gap, pointers, layout) = (n, max(2, min(160, words * 2)), max(0, min(512, gapped)), all, .display)
                address = all.first ?? 0
                for (r, v) in zip(counts, [planes, across * 8, down, gap]) { r.value = Double(v) }
                layouts.selected = 2
                field.text = "$" + hexa(address)
                shape()
            }
        }
    }
    /// From one line to the next.
    private var line: Int { across + gap }
    /// Where a line of a plane starts.
    private func place(_ plane: Int, _ y: Int) -> UInt32 {
        switch layout {
        case .planes: address &+ UInt32(plane * line * down + y * line)
        case .lines: address &+ UInt32((y * planes + plane) * line)
        case .display: (pointers.indices.contains(plane) ? pointers[plane] : address) &+ UInt32(y * line)
        }
    }

    private func ask() -> @Sendable (Amiga) throws -> CGImage? {
        let (a, h, n, own) = (across, down, planes, own)
        let rows = (0..<h).map { y in (0..<n).map { place($0, y) } }
        return { s in
            let c = own ? (s.object("hardware")["display"] as? JSON)?["colours"] as? [Int] ?? [] : []
            let most = 1 << n
            var rgb = (0..<most).map { i in let g = UInt32(i * 255 / max(1, most - 1)); return 0xFF00_0000 | g << 16 | g << 8 | g }
            if own {
                for i in 0..<most {
                    // (Six planes are sixteen shades of each, or half as bright.)
                    let v = i < c.count ? c[i] : i < 64 && i - 32 >= 0 && i - 32 < c.count ? c[i - 32] >> 1 & 0x7F7F7F : 0
                    rgb[i] = 0xFF00_0000 | UInt32(v & 0xFF) << 16 | UInt32(v & 0xFF00) | UInt32(v >> 16 & 0xFF)
                }
            }
            var px = [UInt32](repeating: 0, count: a * 8 * h)
            for (y, l) in rows.enumerated() {
                let b = l.map { s.peek($0, a) }
                for x in 0..<(a * 8) {
                    var v = 0
                    for p in 0..<n { v |= Int(b[p][x >> 3] >> UInt8(7 - (x & 7)) & 1) << p }
                    px[y * a * 8 + x] = rgb[v]
                }
            }
            return CGImage.pixels(px, width: a * 8, height: h)
        }
    }
}
