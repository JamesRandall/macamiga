import AmigaKit
import CGtk
import Foundation
import Observation

/// A machine that's being thought about: fitting it restarts the Amiga, as
/// switching off and on would, so nothing changes until Restart.
@MainActor @Observable
final class Draft {
    var setup: MachineSetup
    /// What's there now, to mark: nothing, for one that's being made.
    @ObservationIgnored let fitted: () -> MachineSetup?
    init(_ s: MachineSetup, fitted: @escaping () -> MachineSetup?) { (setup, self.fitted) = (s, fitted) }
}

/// Machine ▸ Configure Machine: the model, processor, memory, drives, ROM and
/// hard discs in one place.
@MainActor
enum ConfigureWindow {
    static let pages = ["Model", "CPU & Memory", "Floppies & TV", "ROM", "Hard Discs"]
    private static var m: Machine { .shared }

    static func make() -> Window { make(page: 0) }
    static func make(page: Int, draft from: MachineSetup? = nil) -> Window {
        let d = Draft(from ?? m.setup) { m.setup }
        let title = Label("", style: "title-2").xalign(0), about = Label("", style: "dim-label").xalign(0).ellipsize(), icon = Icon("computer-symbolic", size: 36)
        let menu = MenuButton(label: "Configuration", menu: Menu {
            MenuSection { MenuItem("Save to My Machines…", "app.save-machine"); MenuItem("My Machines", "app.machines") }
            MenuSection { MenuItem("As It Was Sold", "win.as-sold") }
        }).align(vertical: GTK_ALIGN_CENTER)
        let tabs = SetupPages.tabs(d, names: pages, selected: page) { Ask.tell("Configure Machine", $0) }
        // AROS wants more than a Kickstart does.
        let short = Label("").xalign(0).wrap().expand(horizontal: true), room = Box(.horizontal, spacing: 12) {
            Icon("application-x-firmware-symbolic", size: 24)
            short
            Button("Add Memory") { var s = d.setup; (s.chip, s.slow) = (max(s.chip, 512), max(s.slow, 512)); d.setup = s }.align(vertical: GTK_ALIGN_CENTER)
        }.style("bar")
        room.track {
            _ = AppSettings.shared.romsNumber
            let r = AppSettings.roms.room(for: d.setup)
            room.isVisible = r != .enough
            short.text = r == .tooLittle ? "AROS needs more memory than this. A Kickstart of your own doesn’t." : "This is only just enough memory for AROS, so some programs won’t fit."
        }
        let what = Label("", style: "heading").xalign(0), why = Label("", style: "dim-label").xalign(0).wrap()
        let restart = Button("") {
            do { if d.setup.model != m.setup.model { try m.replace(with: d.setup) } else { try m.fit(d.setup) } } catch { Ask.tell("Configure Machine", error.localizedDescription) }
        }.style("suggested-action").align(vertical: GTK_ALIGN_CENTER)
        let bar = Box(.horizontal, spacing: 12) {
            Icon("dialog-warning-symbolic", size: 24)
            Box(.vertical, spacing: 2) { what; why }.expand(horizontal: true)
            Button("Revert") { d.setup = m.setup }.align(vertical: GTK_ALIGN_CENTER)
            restart
        }.style("bar")
        let w = toolWindow("Configure Machine", 800, 700, Box(.vertical) {
            Box(.horizontal, spacing: 16) { icon; Box(.vertical, spacing: 2) { title; about }.expand(horizontal: true); menu }.margin(top: 8, bottom: 14, start: 24, end: 24)
            tabs.group.align(horizontal: GTK_ALIGN_CENTER).margin(bottom: 8)
            tabs.stack
            room
            bar
        })
        w.minimumSize(width: 720, height: 500)
        let sold = w.action("as-sold") { let h = d.setup.hardDiscs; d.setup = d.setup.info.asSold; d.setup.hardDiscs = h }
        w.track {
            let s = d.setup, now = m.setup, other = s.model != now.model
            _ = AppSettings.shared.romsNumber
            title.text = s.info.title
            icon.name = s.info.icon
            about.text = [s.summary, AppSettings.roms.rom(for: s)?.name].compactMap { $0 }.joined(separator: " · ")
            bar.isVisible = s != now
            what.text = other ? "Restart as the \(s.info.title)" : "Restart to fit the changes"
            why.text = other ? "A new machine, with nothing in its floppy drives." : "As switching off and on: what’s in memory is lost. Floppies stay in their drives."
            restart.label = m.isOn ? "Restart Machine" : "Fit"
            sold.isEnabled = s != s.info.asSold
        }
        // (It may be changed from elsewhere.)
        var last = m.setup
        w.track { let now = m.setup; if now != last { last = now; MainLoop.after(0) { d.setup = now } } }
        return w
    }
}

extension AmigaModel {
    var icon: String {
        switch name {
        case "a500", "a500plus", "a600", "a1200": "input-keyboard-symbolic"
        case "cd32": "input-gaming-symbolic"
        case "cdtv": "media-optical-symbolic"
        default: "computer-symbolic"
        }
    }
}

/// The pages, for Configure Machine and for one that isn't there yet.
@MainActor
enum SetupPages {
    typealias Fail = @MainActor (String) -> Void

    static func tabs(_ d: Draft, names: [String], selected: Int = 0, _ fail: @escaping Fail) -> Tabs {
        let all = [models(d), processor(d), drives(d), roms(d, fail), hardDiscs(d, fail)]
        return Tabs(zip(names, all).map { ($0, ScrolledWindow($1.margin(top: 12, bottom: 20, start: 24, end: 24), horizontal: GTK_POLICY_NEVER)) }, selected: selected)
    }

    // MARK: Pieces

    private static func heading(_ title: String?, _ about: String) -> Widget {
        Box(.vertical, spacing: 2) { if let title { Label(title, style: "title-4").xalign(0) }; Label(about, style: "dim-label").xalign(0).wrap() }.expand(horizontal: true)
    }
    private static func grid(_ cards: [Widget], columns: UInt32) -> Widget {
        let f = FlowBox(spacing: 12, minColumns: 2, maxColumns: columns)
        gtk_flow_box_set_homogeneous(cast(f.widget), 1)
        f.set(cards)
        return f.align(vertical: GTK_ALIGN_START)
    }
    struct Tag { let text: String, style: String; init(_ t: String, _ style: String = "plain") { (text, self.style) = (t, style) } }
    /// Something that can be fitted.
    private static func card(_ icon: String, _ title: String, _ subtitle: String?, _ detail: String?, _ tags: [Tag], width: Int32 = 200, chosen: @escaping () -> Bool, fitted: @escaping () -> Bool, _ choose: @escaping () -> Void) -> Button {
        let little = subtitle == nil && detail == nil, mark = Label(little ? "✓" : "Fitted", style: "fitted").align(vertical: GTK_ALIGN_CENTER).tooltip("Fitted")
        let b = Button(child: Box(.vertical, spacing: 6) {
            Box(.horizontal, spacing: 8) { Icon(icon); Label(title, style: "heading").xalign(0).ellipsize().expand(horizontal: true); mark }
            if let subtitle { Label(subtitle, style: "caption", "dim-label").xalign(0).ellipsize() }
            if let detail { Label(detail, style: "dim-label").xalign(0).wrap().maxWidthChars(24) }
            if !tags.isEmpty {
                Spacer().expand(vertical: true)
                Box(.horizontal, spacing: 4) { for t in tags { let l = Label(t.text, style: "tag"); l.style(t.style) } }
            }
        }, choose).style("choice").size(width: width)
        b.track { let on = chosen(); b.setStyle("chosen", on); mark.isVisible = fitted(); b.accessibleLabel(title + (on ? ", chosen" : "")) }
        return b
    }

    // MARK: The pages

    private static func models(_ d: Draft) -> Widget {
        Box(.vertical, spacing: 10) {
            heading(nil, "Each model remembers its own processor, memory, drives, ROM and hard discs. For games before 1992 the A500’s the one; for those that say AGA, the A1200.")
            grid(AmigaModel.all.map { m in
                card(m.icon, m.title, "\(m.year)", m.about, [Tag(["ocs": "OCS", "ecs-agnus": "ECS Agnus", "ecs": "ECS", "aga": "AGA"][m.asSold.chipset] ?? "", m.hasAGA ? "aga" : "plain"), Tag(m.asSold.cpu)] + (["cd32", "cdtv"].contains(m.name) ? [Tag("No CD drive yet", "odd")] : []),
                     chosen: { d.setup.model == m.name }, fitted: { _ = d.setup; return d.fitted()?.model == m.name }) {
                    // A model brings back what was last fitted to it.
                    if m.name != d.setup.model { d.setup = AppSettings.shared.setup(for: m.name) }
                }
            }, columns: 3)
        }
    }

    private struct CPU { let name: String, mhz: Double, about: String; var fpu = false }
    private static let accelerators = [CPU(name: "68010", mhz: 7.09, about: "Dropped into the socket for a little more speed."), CPU(name: "68EC020", mhz: 14.18, about: "32 bits, and a small cache."),
                                       CPU(name: "68030", mhz: 25, about: "An early accelerator card.", fpu: true), CPU(name: "68030", mhz: 50, about: "The Blizzard everyone wanted.", fpu: true),
                                       CPU(name: "68040", mhz: 40, about: "Quick, and hot.", fpu: true), CPU(name: "68060", mhz: 50, about: "The fastest there was.", fpu: true), CPU(name: "68060", mhz: 100, about: "Faster than there was.", fpu: true)]
    /// It has 32-bit addresses.
    private static func isWide(_ s: MachineSetup) -> Bool { ["68020", "68030", "68040", "68060"].contains(s.cpu) }
    private static func processor(_ d: Draft) -> Widget {
        let page = Bin()
        var shown = ""
        // (What there is depends on the model.)
        page.track {
            let m = d.setup.info
            // (And what memory there can be on the chips and the processor.)
            let wide = isWide(d.setup), chips = d.setup.chipset
            guard "\(m.name) \(wide) \(chips)" != shown else { return }
            shown = "\(m.name) \(wide) \(chips)"
            let sold = m.asSold, all = [CPU(name: sold.cpu, mhz: sold.mhz, about: "As it came.", fpu: sold.fpu)] + accelerators.filter { !($0.name == sold.cpu && $0.mhz <= sold.mhz) && $0.name != "68010" || sold.cpu == "68000" }
            let its = { () -> MachineSetup? in d.fitted().flatMap { $0.model == d.setup.model ? $0 : nil } }
            let fpu = CheckButton("A 68882, for floating-point sums") { if d.setup.fpu != $0 { d.setup.fpu = $0 } }
            fpu.track { fpu.isVisible = ["68EC020", "68020", "68030"].contains(d.setup.cpu); fpu.isOn = d.setup.fpu }
            @MainActor func memory(_ title: String, _ about: String, _ sizes: [Int], _ which: WritableKeyPath<MachineSetup, Int>) -> Widget {
                Box(.vertical, spacing: 10) {
                    heading(title, about)
                    grid(sizes.map { n in
                        card("application-x-firmware-symbolic", n == 0 ? "None" : MachineSetup.size(n), nil, nil, sold[keyPath: which] == n ? [Tag("As sold")] : [], width: 110, chosen: { d.setup[keyPath: which] == n }, fitted: { its()?[keyPath: which] == n }) { d.setup[keyPath: which] = n }
                    }, columns: 5)
                }
            }
            page.child = Box(.vertical, spacing: 24) {
                Box(.vertical, spacing: 10) {
                    heading("Processor", "Many games count on the speed it came with. Workbench, and later games, are glad of more.")
                    grid(all.enumerated().map { i, c in
                        card("application-x-firmware-symbolic", c.name, "\(c.mhz.formatted(.number.precision(.fractionLength(0...1)))) MHz", c.about, i == 0 ? [Tag("As sold")] : c.mhz == 100 ? [Tag("Faster than real", "odd")] : [], width: 160,
                             chosen: { d.setup.cpu == c.name && d.setup.mhz == c.mhz }, fitted: { its()?.cpu == c.name && its()?.mhz == c.mhz }) { var s = d.setup; (s.cpu, s.mhz, s.fpu) = (c.name, c.mhz, c.fpu)
                            // (Memory above 16 MB needs somewhere to be reached from.)
                            if !isWide(s) { (s.fast32, s.zorro3) = (0, 0) }
                            d.setup = s
                        }
                    }, columns: 4)
                    fpu
                }
                memory("Chip Memory", "What the graphics and sound chips can reach: their pictures and samples have to be in it.", m.hasAGA ? [2048] : chips == "ocs" ? [256, 512, 1024] : [512, 1024, 2048], \.chip)
                if ["a500", "a500plus", "a2000", "a1000"].contains(m.name) { memory("Slow Memory", "The A500’s trapdoor expansion. Most games from 1989 on expect 512K of it.", [0, 512, 1024, 1536], \.slow) }
                memory("Fast Memory", "On a card that finds itself a place. Programs run quicker in it, as the chips can’t get in the way.", [0, 1024, 2048, 4096, 8192], \.fast)
                if wide { memory("Memory on the Accelerator", "As much as you like, at the processor’s full speed.", [0, 4096, 8192, 16384, 32768, 65536, 131_072], \.fast32) }
                if wide, m.hasZorro3 { memory("Zorro III Memory", "On a 32-bit card.", [0, 16384, 65536, 131_072, 262_144], \.zorro3) }
            }
        }
        return page
    }

    private static func drives(_ d: Draft) -> Widget {
        let television = ToggleGroup(["PAL: 50 pictures a second", "NTSC: 60"], selected: d.setup.ntsc ? 1 : 0) { if d.setup.ntsc != ($0 == 1) { d.setup.ntsc = $0 == 1 } }
        television.track { television.selected = d.setup.ntsc ? 1 : 0 }
        // (AGA's only on its own machines.)
        let old = [("ocs", "Original"), ("ecs-agnus", "Enhanced Agnus"), ("ecs", "Enhanced")]
        let chips = ToggleGroup(old.map(\.1)) { if !d.setup.info.hasAGA, d.setup.chipset != old[$0].0 { d.setup.chipset = old[$0].0 } }, aga = Label("AGA", style: "heading").xalign(0)
        chips.track { chips.isVisible = !d.setup.info.hasAGA; aga.isVisible = d.setup.info.hasAGA; if let i = old.firstIndex(where: { $0.0 == d.setup.chipset }) { chips.selected = i } }
        let clock = SwitchRow("Battery-backed clock", subtitle: "It’s set by your computer’s.") { if d.setup.clock != $0 { d.setup.clock = $0 } }
        clock.track { clock.isOn = d.setup.clock }
        return Box(.vertical, spacing: 24) {
            Box(.vertical, spacing: 10) {
                heading("Floppy Drives", "With more than one, the next discs of a game go in by themselves. A few games mind there being any but the first, and each takes a little memory.")
                for n in 0..<4 {
                    let g = ToggleGroup(["None", "Double density, 880K", "High density, 1.76 MB"], selected: d.setup.floppies[n]) { v in
                        guard d.setup.floppies[n] != v else { return }
                        var f = d.setup.floppies
                        f[n] = v
                        if let e = f.firstIndex(of: 0) { for i in e..<4 { f[i] = 0 } }
                        d.setup.floppies = f
                    }
                    let _ = g.track { g.selected = d.setup.floppies[n]; g.isEnabled = n == 0 || d.setup.floppies[n - 1] != 0 }
                    Box(.horizontal, spacing: 10) { Icon("media-floppy-symbolic"); Label(Machine.drive(n)).widthChars(5).xalign(0); g }
                }
            }
            Box(.vertical, spacing: 10) {
                heading("Television", "European games run a sixth faster on an American machine, with their bottom cut off; American ones run slowly on a European one.")
                television.align(horizontal: GTK_ALIGN_START)
            }
            Box(.vertical, spacing: 10) {
                heading("Chips", "The graphics chips it was made with, or later ones. AGA’s only on its own machines.")
                chips.align(horizontal: GTK_ALIGN_START)
                aga
                PreferencesGroup { clock }
            }
        }
    }

    private static func roms(_ d: Draft, _ fail: @escaping Fail) -> Widget {
        let page = Bin()
        var shown = ""
        page.track {
            let number = AppSettings.shared.romsNumber, roms = AppSettings.roms, m = d.setup.info, best = roms.best(for: m), key = "\(number) \(m.name) \(best?.id ?? "")"
            guard key != shown else { return }
            shown = key
            let cards = [card("starred-symbolic", "Automatic", best.map { "Now: \($0.name)" }, "The best there is for the \(m.title).", [], chosen: { d.setup.rom.isEmpty }, fitted: { _ = d.setup; return d.fitted()?.rom.isEmpty == true }) { d.setup.rom = "" }]
                + roms.kickstarts.map { r in
                    let c = card(r.isBuiltIn ? "starred-symbolic" : "application-x-firmware-symbolic", r.name, r.isBuiltIn ? "Built in" : r.id,
                                 r.suits(m) ? (r.isBuiltIn ? "For every model." : r.sound ? "Its checksum’s right." : "Its checksum’s wrong: it may be damaged.") : "Made for other models than the \(m.title).",
                                 [Tag("\(r.version).\(r.revision)"), Tag("\(r.size / 1024)K")],
                                 chosen: { d.setup.rom == r.id }, fitted: { _ = d.setup; return d.fitted()?.rom == r.id }) { d.setup.rom = r.id }
                    if !r.suits(m) { c.opacity(0.6) }
                    if !r.isBuiltIn {
                        c.onContextClick { x, y in
                            contextMenu(c, x, y, [("Show in Files", { Platform.reveal(r.url) }), ("Move to Trash", {
                                do { try roms.remove(r) } catch { fail(error.localizedDescription) }
                                if d.setup.rom == r.id { d.setup.rom = "" }
                                AppSettings.shared.romsNumber += 1
                            })])
                        }
                    }
                    return c
                }
            page.child = Box(.vertical, spacing: 10) {
                Box(.horizontal, spacing: 12) {
                    heading(nil, "The operating system’s heart. AROS, a free one, comes with MacAmiga and runs some games and demos. For everything else add your own Kickstart ROMs: dumped from your machines, or bought in Amiga Forever.")
                    Button("Add ROMs…") { Windows.open(.roms) }.align(vertical: GTK_ALIGN_START)
                }
                grid(cards, columns: 3)
                if !roms.extended.isEmpty { Label("Also there: \(roms.extended.map(\.name).joined(separator: ", ")). They’re used with the ROMs they go with.", style: "dim-label").xalign(0).wrap() }
                Label("Drop ROM files, folders or archives here to add them.", style: "dim-label").xalign(0)
            }
        }
        page.onDropFiles { u, _, _ in Windows.open(.roms); Task { await ROMAdder.shared.add(u) }; return true }
        return page
    }

    private static func hardDiscs(_ d: Draft, _ fail: @escaping Fail) -> Widget {
        func fit(_ u: URL) {
            do {
                guard let l = try Amiga.command("look", ["path": u.path]) as? JSON, l["kind"] as? String == "hardDisc" else { throw AmigaError("“\(u.lastPathComponent)” isn’t a hard disc image.") }
                guard !d.setup.hardDiscs.contains(where: { $0.path == u.path }) else { return }
                d.setup.hardDiscs.append(MachineSetup.HardDisc(path: u.path, readOnly: !FileManager.default.isWritableFile(atPath: u.path)))
            } catch { fail(error.localizedDescription) }
        }
        func about(_ h: MachineSetup.HardDisc) -> String {
            guard let i = (try? Amiga.command("image", ["path": h.path])) as? JSON else { return "It isn’t where it was: \(h.path)" }
            let bytes = { (v: Any?) in ByteCountFormatter.string(fromByteCount: Int64(v as? Int ?? 0), countStyle: .binary) }
            return ([bytes(i["bytes"])] + (i["partitions"] as? [JSON] ?? []).map { p in "\(p["name"] as? String ?? p["device"] as? String ?? "?") \(p["format"] as? String ?? ""), \(bytes(p["free"])) free" }).joined(separator: " · ")
        }
        let rows = Box(.vertical, spacing: 12)
        rows.track {
            let all = d.setup.hardDiscs
            rows.set {
                if all.isEmpty { StatusPage(icon: "drive-harddisk-symbolic", title: "No Hard Discs", description: "Make one, empty or with files from your computer or an archive on it, or drop an HDF here.").compact() }
                for (i, h) in all.enumerated() {
                    Box(.horizontal, spacing: 10) {
                        Icon("drive-harddisk-symbolic", size: 28)
                        Box(.vertical, spacing: 3) { Label(h.name, style: "heading").xalign(0).ellipsize(); Label(about(h), style: "dim-label").xalign(0).wrap() }.expand(horizontal: true)
                        CheckButton("Read only", isOn: h.readOnly) { if d.setup.hardDiscs.indices.contains(i), d.setup.hardDiscs[i].readOnly != $0 { d.setup.hardDiscs[i].readOnly = $0 } }
                        Button(icon: "go-up-symbolic") { d.setup.hardDiscs.swapAt(i, i - 1) }.style("flat").enabled(i > 0).tooltip("Earlier")
                        Button(icon: "folder-symbolic") { Platform.reveal(URL(fileURLWithPath: h.path)) }.style("flat").tooltip("Show in Files")
                        Button(icon: "media-eject-symbolic") { d.setup.hardDiscs.remove(at: i) }.style("flat").tooltip("Take it out. The file stays where it is.")
                    }.margin(14).wrapped("card").expand(vertical: false)
                }
            }
        }
        let page = Box(.vertical, spacing: 12) {
            Box(.horizontal, spacing: 8) {
                heading(nil, "Images of whole discs, or of single partitions. The first one that can be starts the machine, when there’s no floppy in.")
                Button("New…") { NewHardDisc.show(fit) }.align(vertical: GTK_ALIGN_START)
                Button("Add…") { Platform.chooseSeveral([], "Choose hard disc images") { $0.forEach(fit) } }.align(vertical: GTK_ALIGN_START)
            }
            rows
        }
        page.onDropFiles { u, _, _ in u.forEach(fit); return true }
        return page
    }
}

/// A hard disc to make, with something on it or nothing.
@MainActor
enum NewHardDisc {
    @discardableResult
    static func show(_ done: @escaping @MainActor (URL) -> Void) -> Dialog {
        var files: [URL] = [], working = false, megabytes = 100, fast = true
        let sizes = [10, 20, 50, 100, 250, 500, 1000, 2000]
        let create = Button("Create").style("suggested-action"), cancel = Button("Cancel"), busy = Spinner().visible(false), wrong = Label("", style: "error").wrap().visible(false)
        let name = EntryRow("Name", text: "Work"), chosen = ActionRow("Put on it", subtitle: "Files, folders, or ZIP and LHA archives to unpack onto it")
        func took(_ u: [URL]) { files += u.filter { !files.contains($0) }; chosen.subtitle = files.map(\.lastPathComponent).joined(separator: ", ") }
        chosen.suffix(Button("Files…") { Platform.chooseSeveral([], "Choose files or archives", took) }.align(vertical: GTK_ALIGN_CENTER))
            .suffix(Button("Folder…") { FileDialogs.chooseFolder(title: "Choose a folder") { if let u = $0 { took([u]) } } }.align(vertical: GTK_ALIGN_CENTER))
        let page = PreferencesPage {
            PreferencesGroup {
                name
                ComboRow("Size", items: sizes.map { $0 < 1000 ? "\($0) MB" : "\($0 / 1000) GB" }, selected: 3) { megabytes = sizes[$0] }
                ComboRow("File system", items: ["Fast (FFS)", "Old (OFS)"]) { fast = $0 == 0 }
                chosen
            }
            PreferencesGroup { wrong }
        }
        let d = Dialog(title: "New Hard Disc", content: ToolbarView(content: page).top(HeaderBar().showsWindowButtons(start: false, end: false).start(cancel).end(create).end(busy)), width: 500)
        cancel.onClicked { d.close() }
        create.onClicked {
            let plain = name.text.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: "[/:]", with: "-", options: .regularExpression)
            guard !plain.isEmpty, !working else { return }
            var u = AppSettings.hardDiscFolder.appendingPathComponent("\(plain).hdf"), n = 2
            while FileManager.default.fileExists(atPath: u.path) { u = AppSettings.hardDiscFolder.appendingPathComponent("\(plain) \(n).hdf"); n += 1 }
            let a = AmigaKit.Box<JSON>(["path": u.path, "label": plain, "megabytes": megabytes, "format": fast ? "ffs" : "ofs", "files": files.map(\.path)]), to = u
            working = true
            (busy.isVisible, create.isEnabled) = (true, false)
            Task { @MainActor in
                let r = await Task.detached { () -> String? in do { try Amiga.command("new_hard_disc", a.value); return nil } catch { return error.localizedDescription } }.value
                working = false
                (busy.isVisible, create.isEnabled) = (false, true)
                if let r { wrong.text = r; wrong.isVisible = true } else { done(to); d.close() }
            }
        }
        d.defaultWidget(create)
        d.present(over: Ask.parent)
        return d
    }
}
