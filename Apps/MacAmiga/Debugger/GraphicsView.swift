import AmigaKit
import SwiftUI

/// Memory as pictures: find the bobs, fonts and screens in a game.
struct GraphicsView: View {
    enum Layout: String, CaseIterable, Identifiable { case planes = "One after another", lines = "Line by line", display = "As it’s shown"; var id: Self { self } }
    @State private var machine = Machine.shared
    @State private var address: UInt32 = 0
    @State private var field = "$0"
    @State private var planes = 1
    @State private var across = 40
    @State private var down = 256
    @State private var gap = 0
    @State private var layout = Layout.display
    /// Where each plane is, when it's what's on the screen.
    @State private var pointers: [UInt32] = []
    @State private var ownColours = true
    @State private var zoom = 2.0
    @State private var image: CGImage?
    @State private var over: String?

    var body: some View {
        HSplitView {
            ScrollView([.horizontal, .vertical]) {
                if let image {
                    Image(decorative: image, scale: 1).resizable().interpolation(.none)
                        .frame(width: Double(across * 8) * zoom / (across > 60 ? 2 : 1), height: Double(down) * zoom)
                        .onContinuousHover { p in
                            if case .active(let at) = p {
                                let x = Int(at.x / (8 * zoom / (across > 60 ? 2 : 1))), y = Int(at.y / zoom)
                                over = x >= 0 && y >= 0 && x < across && y < down ? "$\(hexa(place(0, y) + UInt32(x)))" : nil
                            } else { over = nil }
                        }
                        .onTapGesture { if let over { NSPasteboard.general.clearContents(); NSPasteboard.general.setString(over, forType: .string) } }
                        .padding(16)
                        .accessibilityLabel("Memory from \(field) as a picture")
                }
            }
            .frame(minWidth: 420, maxWidth: .infinity, maxHeight: .infinity)
            .background(Color(white: 0.12))
            Form {
                Section {
                    Button("What’s on the Screen") { screen() }
                    TextField("Address", text: $field).onSubmit { go() }
                    HStack {
                        Text("A page"); Spacer()
                        Button("◀︎") { move(-page) }.help("Back a page")
                        Button("▶︎") { move(page) }.help("On a page")
                    }
                    HStack { Text("A line"); Spacer(); Button("−") { move(-(across + gap)) }; Button("+") { move(across + gap) } }
                    HStack { Text("A word"); Spacer(); Button("−") { move(-2) }; Button("+") { move(2) } }
                }
                Section {
                    Stepper("Planes: \(planes)", value: $planes, in: 1...8)
                    Picker("Planes are", selection: $layout) { ForEach(Layout.allCases) { Text($0.rawValue).tag($0) } }
                    Stepper("Pixels across: \(across * 8)", value: $across, in: 2...160, step: 2)
                    Stepper("Lines: \(down)", value: $down, in: 8...1024, step: 8)
                    Stepper("Bytes between lines: \(gap)", value: $gap, in: 0...512, step: 2)
                    Toggle("The screen’s colours", isOn: $ownColours)
                }
                Section { Slider(value: $zoom, in: 1...8) { Text("Zoom") }; LabeledContent("Under the pointer", value: over ?? "—") }
            }
            .formStyle(.grouped).frame(minWidth: 270, idealWidth: 290, maxWidth: 330)
        }
        .frame(minWidth: 740, minHeight: 460)
        .navigationTitle("Graphics")
        .toolbar { Button { copy() } label: { Label("Copy", systemImage: "doc.on.doc") }.help("Copy the picture") }
        .disabled(!machine.isOn)
        .task { screen(); while !Task.isCancelled { await draw(); try? await Task.sleep(for: .milliseconds(100)) } }
    }

    private var page: Int { (across + gap) * down * (layout == .lines ? planes : 1) }
    private func move(_ n: Int) {
        if layout == .display { layout = .planes }
        address = UInt32(clamping: max(0, Int(address) + n))
        field = "$" + hexa(address)
    }
    private func go() {
        let e = field
        machine.host?.send { s in
            let v = u32(s.object("evaluate", ["expression": e])["value"])
            Task { @MainActor in address = v & ~1; if layout == .display { layout = .planes } }
        }
    }
    /// What the copper's list says the bitplanes are, at the start of the picture.
    private func screen() {
        machine.host?.send { s in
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
            Task { @MainActor in
                (planes, across, gap, pointers, layout) = (n, max(2, min(160, words * 2)), max(0, min(512, gapped)), all, .display)
                address = all.first ?? 0
                field = "$" + hexa(address)
            }
        }
    }
    /// Where a line of a plane starts.
    private func place(_ plane: Int, _ y: Int) -> UInt32 {
        let line = across + gap
        switch layout {
        case .planes: return address &+ UInt32(plane * line * down + y * line)
        case .lines: return address &+ UInt32((y * planes + plane) * line)
        case .display: return (pointers.indices.contains(plane) ? pointers[plane] : address) &+ UInt32(y * line)
        }
    }

    private func draw() async {
        let (a, h, n, own) = (across, down, planes, ownColours)
        let rows = (0..<h).map { y in (0..<n).map { place($0, y) } }
        let r = try? await machine.host?.answer { s -> CGImage? in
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
        if let i = r ?? nil { image = i }
    }
    private func copy() {
        guard let image else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.writeObjects([NSImage(cgImage: image, size: .zero)])
    }
}
