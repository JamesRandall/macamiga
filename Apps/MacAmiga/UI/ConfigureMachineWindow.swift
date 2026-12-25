import AmigaKit
import SwiftUI

/// Machine ▸ Configure Machine: the model, processor, memory, drives, ROM and
/// hard discs in one place.
///
/// It's chosen as a draft: fitting it restarts the Amiga, as switching off
/// and on would, so nothing changes until Restart.
struct ConfigureMachineWindow: View {
    enum Tab: String, CaseIterable { case model, processor, drives, rom, hardDiscs }
    @State private var machine = Machine.shared
    @State private var settings = AppSettings.shared
    @State private var draft: MachineSetup
    @State private var tab: Tab
    @State private var error: String?

    init(tab: Tab = .model, draft: MachineSetup? = nil) {
        _draft = State(initialValue: draft ?? Machine.shared.setup)
        _tab = State(initialValue: tab)
    }

    private var pending: Bool { draft != machine.setup }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            header.padding(.horizontal, 20).padding(.top, 16).padding(.bottom, 12)
            TabView(selection: $tab) {
                page { SetupModel(draft: $draft, fitted: machine.setup) }.tabItem { Text("Model") }.tag(Tab.model)
                page { SetupProcessor(draft: $draft, fitted: machine.setup) }.tabItem { Text("CPU & Memory") }.tag(Tab.processor)
                page { SetupDrives(draft: $draft) }.tabItem { Text("Floppies & TV") }.tag(Tab.drives)
                page { SetupROM(draft: $draft, fitted: machine.setup, error: $error) }.tabItem { Text("ROM") }.tag(Tab.rom)
                page { SetupHardDiscs(draft: $draft, fitted: machine.setup, error: $error) }.tabItem { Text("Hard Discs") }.tag(Tab.hardDiscs)
            }
            .padding(.horizontal, 16).padding(.bottom, 16)
        }
        .frame(minWidth: 720, idealWidth: 780, maxWidth: 1200, minHeight: 500, idealHeight: 660, maxHeight: 950)
        .safeAreaInset(edge: .bottom, spacing: 0) { restartBar }
        .animation(.snappy(duration: 0.25), value: draft)
        .onChange(of: machine.setup) { draft = machine.setup }
        .navigationTitle("Configure Machine")
        .alert("Configure Machine", isPresented: Binding(get: { error != nil }, set: { if !$0 { error = nil } })) { Button("OK") {} } message: { Text(error ?? "") }
    }

    private func page(@ViewBuilder _ content: () -> some View) -> some View {
        ScrollView { content().padding(16).frame(maxWidth: .infinity, alignment: .leading) }
    }

    private var header: some View {
        HStack(spacing: 16) {
            Image(systemName: draft.info.symbol).font(.system(size: 32, weight: .light)).foregroundStyle(Color.accentColor).frame(width: 48)
            VStack(alignment: .leading, spacing: 2) {
                Text(draft.info.title).font(.title.weight(.semibold))
                Text([draft.summary, AppSettings.roms.rom(for: draft)?.name].compactMap(\.self).joined(separator: " · ")).font(.callout).foregroundStyle(.secondary)
            }
            Spacer()
            Menu("Configuration") {
                Button("Save to My Machines…") { MyMachines.shared.ask(machine.setup) }
                Button("My Machines") { Windows.open(.machines) }
                Divider()
                Button("As It Was Sold") { let h = draft.hardDiscs; draft = draft.info.asSold; draft.hardDiscs = h }.disabled(draft == draft.info.asSold)
            }.fixedSize()
        }
    }

    @ViewBuilder private var memoryBar: some View {
        let room = AppSettings.roms.room(for: draft)
        if room != .enough {
            HStack(spacing: 12) {
                Image(systemName: "memorychip").font(.title2).foregroundStyle(.orange)
                Text(room == .tooLittle ? "AROS needs more memory than this. A Kickstart of your own doesn’t." : "This is only just enough memory for AROS, so some programs won’t fit.").font(.callout)
                Spacer()
                Button("Add Memory") { draft.chip = max(draft.chip, 512); draft.slow = max(draft.slow, 512) }
            }
            .padding(.horizontal, 20).padding(.vertical, 10)
            .background(.bar).overlay(alignment: .top) { Divider() }
        }
    }

    private var restartBar: some View {
        VStack(spacing: 0) {
            memoryBar
            if pending {
                HStack(spacing: 12) {
                    Image(systemName: "exclamationmark.arrow.circlepath").font(.title2).foregroundStyle(.orange)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(draft.model != machine.setup.model ? "Restart as the \(draft.info.title)" : "Restart to fit the changes").font(.headline)
                        Text(draft.model != machine.setup.model ? "A new machine, with nothing in its floppy drives." : "As switching off and on: what’s in memory is lost. Floppies stay in their drives.").font(.callout).foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button("Revert") { draft = machine.setup }.keyboardShortcut(.cancelAction)
                    Button(machine.isOn ? "Restart Machine" : "Fit") {
                        do { if draft.model != machine.setup.model { try machine.replace(with: draft) } else { try machine.fit(draft) } } catch { self.error = error.localizedDescription }
                    }.buttonStyle(.borderedProminent).keyboardShortcut(.defaultAction)
                }
                .padding(.horizontal, 20).padding(.vertical, 12)
                .background(.bar).overlay(alignment: .top) { Divider() }
                .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .animation(.snappy(duration: 0.25), value: pending)
    }
}

extension AmigaModel {
    var symbol: String {
        switch name {
        case "a500", "a500plus", "a600", "a1200": "keyboard"
        case "cd32": "gamecontroller"
        case "cdtv": "play.rectangle"
        default: "desktopcomputer"
        }
    }
    var badges: [Badge] {
        var b = [Badge(["ocs": "OCS", "ecs-agnus": "ECS Agnus", "ecs": "ECS", "aga": "AGA"][asSold.chipset] ?? "", hasAGA ? .purple : .secondary), Badge(asSold.cpu, .secondary)]
        if ["cd32", "cdtv"].contains(name) { b.append(Badge("No CD drive yet", .orange)) }
        return b
    }
}

// MARK: - The pages

struct SetupModel: View {
    @Binding var draft: MachineSetup
    let fitted: MachineSetup
    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            SectionTitle(nil, detail: "Each model remembers its own processor, memory, drives, ROM and hard discs. For games before 1992 the A500’s the one; for those that say AGA, the A1200.")
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 220), spacing: 12)], spacing: 12) {
                ForEach(AmigaModel.all) { m in
                    ChoiceCard(symbol: m.symbol, title: m.title, subtitle: "\(m.year)", detail: m.about, badges: m.badges, selected: draft.model == m.name, fitted: fitted.model == m.name) {
                        // A model brings back what was last fitted to it.
                        if m.name != draft.model { draft = AppSettings.shared.setup(for: m.name) }
                    }
                }
            }
        }
    }
}

struct SetupProcessor: View {
    @Binding var draft: MachineSetup
    let fitted: MachineSetup
    private struct CPU { let name: String, mhz: Double, about: String; var fpu = false }
    private static let accelerators = [CPU(name: "68010", mhz: 7.09, about: "Dropped into the socket for a little more speed."), CPU(name: "68EC020", mhz: 14.18, about: "32 bits, and a small cache."),
                                       CPU(name: "68030", mhz: 25, about: "An early accelerator card.", fpu: true), CPU(name: "68030", mhz: 50, about: "The Blizzard everyone wanted.", fpu: true),
                                       CPU(name: "68040", mhz: 40, about: "Quick, and hot.", fpu: true), CPU(name: "68060", mhz: 50, about: "The fastest there was.", fpu: true), CPU(name: "68060", mhz: 100, about: "Faster than there was.", fpu: true)]
    private var choices: [CPU] {
        let s = draft.info.asSold
        return [CPU(name: s.cpu, mhz: s.mhz, about: "As it came.", fpu: s.fpu)] + Self.accelerators.filter { !($0.name == s.cpu && $0.mhz <= s.mhz) && $0.name != "68010" || s.cpu == "68000" }
    }
    /// It has 32-bit addresses.
    private var isWide: Bool { ["68020", "68030", "68040", "68060"].contains(draft.cpu) }

    var body: some View {
        VStack(alignment: .leading, spacing: 24) {
            VStack(alignment: .leading, spacing: 10) {
                SectionTitle("Processor", detail: "Many games count on the speed it came with. Workbench, and later games, are glad of more.")
                grid(160) {
                    ForEach(Array(choices.enumerated()), id: \.offset) { i, c in
                        ChoiceCard(symbol: "cpu", title: c.name, subtitle: "\(c.mhz.formatted(.number.precision(.fractionLength(0...1)))) MHz", detail: c.about, badges: i == 0 ? [Badge("As sold", .secondary)] : c.mhz == 100 ? [Badge("Faster than real", .orange)] : [],
                                   selected: draft.cpu == c.name && draft.mhz == c.mhz, fitted: fitted.model == draft.model && fitted.cpu == c.name && fitted.mhz == c.mhz) {
                            (draft.cpu, draft.mhz, draft.fpu) = (c.name, c.mhz, c.fpu)
                            // (Memory above 16 MB needs somewhere to be reached from.)
                            if !isWide { draft.fast32 = 0; draft.zorro3 = 0 }
                        }
                    }
                }
                if ["68EC020", "68020", "68030"].contains(draft.cpu) { Toggle("A 68882, for floating-point sums", isOn: $draft.fpu) }
            }
            memory("Chip Memory", "What the graphics and sound chips can reach: their pictures and samples have to be in it.", draft.info.hasAGA ? [2048] : draft.chipset == "ocs" ? [256, 512, 1024] : [512, 1024, 2048], \.chip)
            if ["a500", "a500plus", "a2000", "a1000"].contains(draft.model) {
                memory("Slow Memory", "The A500’s trapdoor expansion. Most games from 1989 on expect 512K of it.", [0, 512, 1024, 1536], \.slow)
            }
            memory("Fast Memory", "On a card that finds itself a place. Programs run quicker in it, as the chips can’t get in the way.", [0, 1024, 2048, 4096, 8192], \.fast)
            if isWide { memory("Memory on the Accelerator", "As much as you like, at the processor’s full speed.", [0, 4096, 8192, 16384, 32768, 65536, 131_072], \.fast32) }
            if isWide, draft.info.hasZorro3 { memory("Zorro III Memory", "On a 32-bit card.", [0, 16384, 65536, 131_072, 262_144], \.zorro3) }
        }
    }
    private func grid(_ w: CGFloat, @ViewBuilder _ c: () -> some View) -> some View { LazyVGrid(columns: [GridItem(.adaptive(minimum: w), spacing: 12)], spacing: 12, content: c) }
    private func memory(_ title: String, _ about: String, _ sizes: [Int], _ k: WritableKeyPath<MachineSetup, Int>) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            SectionTitle(title, detail: about)
            grid(96) {
                ForEach(sizes, id: \.self) { n in
                    ChoiceCard(symbol: n == 0 ? "circle.slash" : n >= 2048 ? "memorychip.fill" : "memorychip", title: n == 0 ? "None" : MachineSetup.size(n), subtitle: nil, detail: nil,
                               badges: draft.info.asSold[keyPath: k] == n ? [Badge("As sold", .secondary)] : [], selected: draft[keyPath: k] == n, fitted: fitted.model == draft.model && fitted[keyPath: k] == n) { draft[keyPath: k] = n }
                }
            }
        }
    }
}

struct SetupDrives: View {
    @Binding var draft: MachineSetup
    var body: some View {
        VStack(alignment: .leading, spacing: 24) {
            VStack(alignment: .leading, spacing: 10) {
                SectionTitle("Floppy Drives", detail: "With more than one, the next discs of a game go in by themselves. A few games mind there being any but the first, and each takes a little memory.")
                ForEach(0..<4, id: \.self) { d in
                    HStack {
                        Label("DF\(d):", systemImage: "opticaldiscdrive").frame(width: 80, alignment: .leading)
                        Picker("DF\(d):", selection: $draft.floppies[d]) { Text("None").tag(0); Text("Double density, 880K").tag(1); Text("High density, 1.76 MB").tag(2) }
                            .pickerStyle(.segmented).labelsHidden().disabled(d > 0 && draft.floppies[d - 1] == 0)
                    }
                }
                .onChange(of: draft.floppies) { if let n = draft.floppies.firstIndex(of: 0) { for i in n..<4 { draft.floppies[i] = 0 } } }
            }
            VStack(alignment: .leading, spacing: 10) {
                SectionTitle("Television", detail: "European games run a sixth faster on an American machine, with their bottom cut off; American ones run slowly on a European one.")
                Picker("Television", selection: $draft.ntsc) { Text("PAL: 50 pictures a second").tag(false); Text("NTSC: 60").tag(true) }.pickerStyle(.segmented).labelsHidden()
            }
            VStack(alignment: .leading, spacing: 10) {
                SectionTitle("Chips", detail: "The graphics chips it was made with, or later ones. AGA’s only on its own machines.")
                Picker("Chips", selection: $draft.chipset) {
                    if draft.info.hasAGA { Text("AGA").tag("aga") } else { Text("Original").tag("ocs"); Text("Enhanced Agnus").tag("ecs-agnus"); Text("Enhanced").tag("ecs") }
                }.pickerStyle(.segmented).labelsHidden()
                Toggle(isOn: $draft.clock) { Text("Battery-backed clock"); Text("It’s set by your Mac’s.") }
            }
        }
    }
}

struct SetupROM: View {
    @Binding var draft: MachineSetup
    let fitted: MachineSetup
    @Binding var error: String?
    @State private var settings = AppSettings.shared

    var body: some View {
        let _ = settings.romsNumber
        let roms = AppSettings.roms, m = draft.info, best = roms.best(for: m)
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline) {
                SectionTitle(nil, detail: "The operating system’s heart. AROS, a free one, comes with MacAmiga and runs some games and demos. For everything else add your own Kickstart ROMs: dumped from your machines, or bought in Amiga Forever.")
                Button("Add ROMs…") { Windows.open(.roms) }
            }
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 220), spacing: 12)], spacing: 12) {
                ChoiceCard(symbol: "wand.and.stars", title: "Automatic", subtitle: best.map { "Now: \($0.name)" }, detail: "The best there is for the \(m.title).", badges: [], selected: draft.rom.isEmpty, fitted: fitted.rom.isEmpty) { draft.rom = "" }
                ForEach(roms.kickstarts) { r in
                    ChoiceCard(symbol: r.isBuiltIn ? "gift" : "square.stack.3d.up", title: r.name, subtitle: r.isBuiltIn ? "Built in" : r.id, detail: r.suits(m) ? (r.isBuiltIn ? "For every model." : r.sound ? "Its checksum’s right." : "Its checksum’s wrong: it may be damaged.") : "Made for other models than the \(m.title).",
                               badges: [Badge("\(r.version).\(r.revision)", .secondary), Badge("\(r.size / 1024)K", .secondary)], selected: draft.rom == r.id, fitted: fitted.rom == r.id) { draft.rom = r.id }
                        .opacity(r.suits(m) ? 1 : 0.6)
                        .contextMenu {
                            if !r.isBuiltIn {
                                Button("Show in Finder") { NSWorkspace.shared.activateFileViewerSelecting([r.url]) }
                                Button("Move to Trash", role: .destructive) {
                                    do { try roms.remove(r) } catch { self.error = error.localizedDescription }
                                    if draft.rom == r.id { draft.rom = "" }
                                    settings.romsNumber += 1
                                }
                            }
                        }
                }
            }
            if !roms.extended.isEmpty { Text("Also there: \(roms.extended.map(\.name).joined(separator: ", ")). They’re used with the ROMs they go with.").font(.callout).foregroundStyle(.secondary) }
            Text("Drop ROM files, folders or archives here to add them.").font(.callout).foregroundStyle(.tertiary).padding(.top, 6)
        }
        .dropDestination(for: URL.self) { u, _ in Windows.open(.roms); Task { await ROMAdder.shared.add(u) }; return true }
    }
}

struct SetupHardDiscs: View {
    @Binding var draft: MachineSetup
    let fitted: MachineSetup
    @Binding var error: String?
    @State private var making = false

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline) {
                SectionTitle(nil, detail: "Images of whole discs, or of single partitions. The first one that can be starts the machine, when there’s no floppy in.")
                Button("New…") { making = true }
                Button("Add…") { add() }
            }
            if draft.hardDiscs.isEmpty {
                ContentUnavailableView("No Hard Discs", systemImage: "internaldrive", description: Text("Make one, empty or with files from your Mac or an archive on it, or drop an HDF here.")).frame(maxWidth: .infinity).padding(.vertical, 40)
            }
            ForEach(Array(draft.hardDiscs.enumerated()), id: \.element.path) { i, h in
                HStack(spacing: 14) {
                    Image(systemName: "internaldrive").font(.title).foregroundStyle(.secondary)
                    VStack(alignment: .leading, spacing: 3) {
                        Text(h.name).font(.headline)
                        Text(about(h)).font(.callout).foregroundStyle(.secondary)
                    }
                    Spacer()
                    Toggle("Read only", isOn: $draft.hardDiscs[i].readOnly).toggleStyle(.checkbox)
                    Button { draft.hardDiscs.swapAt(i, i - 1) } label: { Image(systemName: "arrow.up") }.disabled(i == 0).help("Earlier")
                    Button { NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: h.path)]) } label: { Image(systemName: "folder") }.help("Show in Finder")
                    Button { draft.hardDiscs.remove(at: i) } label: { Image(systemName: "eject") }.help("Take it out. The file stays where it is.")
                }
                .padding(14)
                .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 12))
            }
        }
        .dropDestination(for: URL.self) { u, _ in u.forEach(fit); return true }
        .sheet(isPresented: $making) { NewHardDiscSheet { fit($0) } }
    }
    private func about(_ h: MachineSetup.HardDisc) -> String {
        guard let d = (try? Amiga.command("image", ["path": h.path])) as? JSON else { return "It isn’t where it was: \(h.path)" }
        let parts = (d["partitions"] as? [JSON] ?? []).map { p in
            "\(p["name"] as? String ?? p["device"] as? String ?? "?") \(p["format"] as? String ?? ""), \(ByteCountFormatter.string(fromByteCount: Int64(p["free"] as? Int ?? 0), countStyle: .binary)) free"
        }
        return (["\(ByteCountFormatter.string(fromByteCount: Int64(d["bytes"] as? Int ?? 0), countStyle: .binary))"] + parts).joined(separator: " · ")
    }
    private func fit(_ u: URL) {
        do {
            guard let d = try Amiga.command("look", ["path": u.path]) as? JSON, d["kind"] as? String == "hardDisc" else { throw AmigaError("“\(u.lastPathComponent)” isn’t a hard disc image.") }
            guard !draft.hardDiscs.contains(where: { $0.path == u.path }) else { return }
            draft.hardDiscs.append(MachineSetup.HardDisc(path: u.path, readOnly: !FileManager.default.isWritableFile(atPath: u.path)))
        } catch { self.error = error.localizedDescription }
    }
    private func add() {
        let p = NSOpenPanel()
        (p.allowsMultipleSelection, p.message, p.directoryURL) = (true, "Choose hard disc images", AppSettings.hardDiscFolder)
        if p.runModal() == .OK { p.urls.forEach(fit) }
    }
}

struct NewHardDiscSheet: View {
    let done: (URL) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var name = "Work"
    @State private var megabytes = 100
    @State private var fast = true
    @State private var files: [URL] = []
    @State private var working = false
    @State private var error: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("New Hard Disc").font(.title2.bold())
            Form {
                TextField("Name", text: $name)
                Picker("Size", selection: $megabytes) { ForEach([10, 20, 50, 100, 250, 500, 1000, 2000], id: \.self) { Text($0 < 1000 ? "\($0) MB" : "\($0 / 1000) GB").tag($0) } }
                Picker("File system", selection: $fast) { Text("Fast (FFS)").tag(true); Text("Old (OFS)").tag(false) }
                LabeledContent("Put on it") {
                    VStack(alignment: .trailing) {
                        ForEach(files, id: \.self) { u in Text(u.lastPathComponent).lineLimit(1) }
                        Button(files.isEmpty ? "Choose Files…" : "Choose Others…") {
                            let p = NSOpenPanel()
                            (p.allowsMultipleSelection, p.canChooseDirectories, p.message) = (true, true, "Files, folders, or ZIP and LHA archives to unpack onto it")
                            if p.runModal() == .OK { files = p.urls }
                        }
                    }
                }
            }.formStyle(.grouped)
            if let error { Text(error).foregroundStyle(.red).font(.callout) }
            HStack {
                if working { ProgressView().controlSize(.small) }
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Create") { create() }.keyboardShortcut(.defaultAction).disabled(name.trimmingCharacters(in: .whitespaces).isEmpty || working)
            }
        }
        .padding(20).frame(width: 460)
    }
    private func create() {
        let plain = name.replacingOccurrences(of: "[/:]", with: "-", options: .regularExpression)
        var u = AppSettings.hardDiscFolder.appendingPathComponent("\(plain).hdf"), n = 2
        while FileManager.default.fileExists(atPath: u.path) { u = AppSettings.hardDiscFolder.appendingPathComponent("\(plain) \(n).hdf"); n += 1 }
        let a: [String: Any] = ["path": u.path, "label": plain, "megabytes": megabytes, "format": fast ? "ffs" : "ofs", "files": files.map(\.path)]
        working = true
        Task {
            let box = Box(a)
            let r = await Task.detached { () -> String? in do { try Amiga.command("new_hard_disc", box.value); return nil } catch { return error.localizedDescription } }.value
            working = false
            if let r { error = r } else { done(u); dismiss() }
        }
    }
}

// MARK: - Pieces

struct Badge: Hashable {
    let text: String, colour: Color
    init(_ t: String, _ c: Color) { (text, colour) = (t, c) }
}

struct SectionTitle: View {
    let title: String?, detail: String
    init(_ title: String?, detail: String) { (self.title, self.detail) = (title, detail) }
    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            if let title { Text(title).font(.title3.weight(.semibold)) }
            Text(detail).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine).accessibilityAddTraits(.isHeader)
    }
}

/// Something that can be fitted.
struct ChoiceCard: View {
    let symbol: String, title: String, subtitle: String?, detail: String?, badges: [Badge], selected: Bool, fitted: Bool
    let action: () -> Void
    @State private var hovering = false
    var body: some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 6) {
                HStack(alignment: .firstTextBaseline) {
                    Image(systemName: symbol).foregroundStyle(selected ? Color.accentColor : .secondary)
                    Text(title).font(.headline).lineLimit(1)
                    Spacer(minLength: 0)
                    if fitted, subtitle == nil, detail == nil { Image(systemName: "checkmark.circle.fill").foregroundStyle(.green).help("Fitted").accessibilityLabel("Fitted") } else if fitted { Text("Fitted").font(.caption2.weight(.semibold)).fixedSize().padding(.horizontal, 6).padding(.vertical, 2).background(.green.opacity(0.2), in: Capsule()).foregroundStyle(.green) }
                }
                if let subtitle { Text(subtitle).font(.caption).foregroundStyle(.secondary).lineLimit(1) }
                if let detail { Text(detail).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true).multilineTextAlignment(.leading) }
                if !badges.isEmpty {
                    Spacer(minLength: 0)
                    HStack(spacing: 4) { ForEach(badges, id: \.self) { b in Text(b.text).font(.caption2.weight(.medium)).lineLimit(1).padding(.horizontal, 6).padding(.vertical, 2).background(b.colour.opacity(0.15), in: Capsule()).foregroundStyle(b.colour) } }
                }
            }
            .padding(12)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .background(selected ? AnyShapeStyle(Color.accentColor.opacity(0.1)) : AnyShapeStyle(.quaternary.opacity(hovering ? 0.8 : 0.45)), in: RoundedRectangle(cornerRadius: 12))
            .overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(selected ? Color.accentColor : .clear, lineWidth: 2) }
            .contentShape(RoundedRectangle(cornerRadius: 12))
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}
