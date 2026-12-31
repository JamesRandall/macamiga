import AmigaKit
import CGtk
import Foundation

/// With MACAMIGA_SELFTEST set to a folder, the app goes through its own
/// windows, saves a picture of each there, writes results.txt, and quits.
/// Its settings and files are its own.
@MainActor
enum SelfTest {
    private static var lines: [String] = []
    private static var folder: URL { AppSettings.selfTestFolder! }

    private static func check(_ what: String, _ ok: Bool, _ detail: String = "") {
        lines.append("\(ok ? "pass" : "FAIL")  \(what)\(detail.isEmpty ? "" : "  (\(detail))")")
        try? lines.joined(separator: "\n").write(to: folder.appendingPathComponent("results.txt"), atomically: true, encoding: .utf8)
    }
    private static func wait(_ s: Double) async { try? await Task.sleep(for: .seconds(s)) }
    private static func until(_ s: Double, _ f: () -> Bool) async -> Bool {
        let end = Date().addingTimeInterval(s)
        while Date() < end { if f() { return true }; await wait(0.05) }
        return f()
    }
    private static func screen() -> String { (try? Machine.shared.host?.ask { $0.screenText }) ?? "" }

    private static func shoot(_ id: Windows.ID, as name: String? = nil) async {
        guard let w = Windows.existing(id) else { return check("window \(id.rawValue)", false) }
        await shoot(w, as: name ?? id.rawValue)
    }
    private static func shoot(_ w: Widget, as name: String) async {
        let u = folder.appendingPathComponent("\(name).png")
        await Capture.writeAfterPaint(w, to: u.path)
        let size = (try? FileManager.default.attributesOfItem(atPath: u.path)[.size] as? Int) ?? 0
        check("window \(name)", size > 2000, "\(w.width)x\(w.height), \(size) bytes")
    }
    /// One that's not among the app's own just now.
    private static func shoot(_ w: Window, _ name: String) async {
        w.present()
        await wait(1)
        await shoot(w, as: name)
        w.close()
    }

    /// A state from further on is somewhere to go at once, not time to wait for.
    private static func loadsLaterStates(_ h: EmulatorHost) async {
        let hz = UInt64(h.published.hz)
        guard let (late, then) = try? h.ask({ s -> (Data, UInt64) in
            let early = s.saveState(), end = s.now + 5 * hz
            while s.now < end { _ = s.run(clocks: hz / 50) }
            let late = (s.saveState(), s.now)
            try s.loadState(early)
            return late
        }) else { return check("keeps a state from further on", false) }
        await wait(0.3)
        try? h.ask { try $0.loadState(late) }
        check("goes on at once from a later state", await until(1) { h.published.now > then + hz / 5 }, "\((Double(h.published.now) - Double(then)) / Double(hz)) s on")
    }

    static func start() {
        // (Its windows may well be behind somebody's.)
        // (And it goes on with none of them open, as the Mac's does.)
        Application.shared.hold()
        let activity = ProcessInfo.processInfo.beginActivity(options: .userInitiated, reason: "Testing")
        Task {
            await run()
            Updates.test { check($0, $1) }
            ProcessInfo.processInfo.endActivity(activity)
            check("finished", true)
            Application.shared.quit()
        }
    }

    /// Reads lines, answers them, and prints them.
    private static let echo = """
    \tsection main,code
    start:\tmove.l 4.w,a6
    \tlea dos,a1
    \tmoveq #0,d0
    \tjsr -552(a6)
    \tmove.l d0,a6
    \tjsr -54(a6)
    \tmove.l d0,d6
    \tjsr -60(a6)
    \tmove.l d0,d7
    \tmove.l #hello,d2
    \tmoveq #7,d3
    .say:\tmove.l d7,d1
    \tjsr -48(a6)
    \tmove.l d6,d1
    \tmove.l #line,d2
    \tmoveq #70,d3
    \tjsr -42(a6)
    \tmove.b #$ff,$bfe301
    \tlea line,a0
    \tmove.w d0,d1
    \tbra.s .n
    .p:\tmove.b (a0)+,$bfe101
    \tmove.w #400,d2
    .w:\tdbra d2,.w
    .n:\tdbra d1,.p
    \taddq.l #5,d0
    \tmove.l d0,d3
    \tmove.l #said,d2
    \tbra.s .say
    dos:\tdc.b "dos.library",0
    hello:\tdc.b "Hello!",10
    said:\tdc.b "Said "
    line:\tds.b 80
    \tend
    """

    /// A menu's command, if it's this key's in that window.
    private static func press(_ command: String, _ key: String, in id: Windows.ID) {
        let c = Commands.all.first { $0.id == command }
        check("\(key) is \(command)’s", c?.keys.contains(key) == true && Commands.keys(in: id).contains(key))
        g_action_group_activate_action(OpaquePointer(Application.shared.app), command, nil)
    }
    /// All that aren't the desktop's own belong to the Amiga.
    private static func functionKeysWork() async {
        Windows.open(.console)
        await wait(0.5)
        var lost: [String] = []
        for i in 0..<10 {
            // (evdev's codes, and 8.)
            let value = UInt32(GDK_KEY_F1) + UInt32(i), code = UInt32(59 + i + 8)
            ConsoleWindow.press?(value, code, GdkModifierType(rawValue: 0))
            if !InputCenter.shared.pressed.keys.contains(UInt8(0x50 + i)) { lost.append("F\(i + 1)") }
            ConsoleWindow.letGo?(code)
        }
        check("F1 to F10 are the Amiga's", lost.isEmpty && Machine.shared.stopReason == nil, "lost \(lost)")
        // (F11 isn't on an Amiga.)
        let taken = Commands.keys(in: .console).filter { !$0.contains("<Alt>") && $0 != "F11" }
        check("no menu takes a key without Alt", taken.isEmpty, "\(taken)")
    }

    private static func shown() -> Data? { Machine.shared.renderer?.image(width: 330, height: 250).map { i in i.pixels.withUnsafeBytes { Data($0) } } }
    /// (A picture can be asked for even when the window's stopped drawing them.)
    private static func isDrawing() async -> (ok: Bool, detail: String) {
        guard let r = Machine.shared.renderer else { return (false, "no screen") }
        let n = r.draws
        await wait(1)
        return (r === Machine.shared.renderer && r.draws - n > 20, "\(r.draws - n) a second")
    }
    /// Closing the window and starting something else: it's the new machine that's to be seen.
    private static func reopens() async {
        let m = Machine.shared
        guard let u = AppSettings.resource("programs")?.appendingPathComponent("Copper.s") else { return check("Copper's included", false) }
        for turn in 1...2 {
            m.open(u)
            _ = await until(20) { m.program == u && !m.hurrying && (m.host?.published.seconds ?? 0) > 6 }
            await wait(1)
            let d = await isDrawing()
            check("the window's drawn, opening \(turn)", d.ok, d.detail)
            check("with what's running", await until(15) { Set((shown() ?? Data()).prefix(80000)).count > 60 })
            guard turn == 1 else { break }
            Windows.close(.console)
            check("closing the window switches off", await until(3) { !m.isOn })
            await wait(0.5)
        }
        m.reset()
        await wait(0.3)
        let a = shown()
        check("and resetting shows", a != nil && Set(a!.prefix(40000)).count < 40, "\(a.map { Set($0.prefix(40000)).count } ?? 0) values")
    }

    /// Fills the screen with red, for good.
    private static let red = """
    \tsection main,code
    \tmove.w #$7fff,$dff09a
    .on:\tmove.w #$7fff,$dff096
    \tmove.w #$200,$dff100
    \tmove.w #$f00,$dff180
    \tbra.s .on
    \tend
    """
    private static func isRed() -> Bool { middle() == 0x0000FF }
    private static func middle() -> UInt32 {
        guard let p = Machine.shared.host?.published.picture, p.rows > 200 else { return 0 }
        return p.pixels[p.rows / 2 * p.width + p.width / 2] & 0xFFFFFF
    }

    /// Adding a ROM: one that only makes the screen green, in a ZIP.
    private static func roms() async {
        let m = Machine.shared, d = folder.appendingPathComponent("ROMs to add")
        try? FileManager.default.createDirectory(at: d, withIntermediateDirectories: true)
        var b = Data(count: 262_144)
        b.replaceSubrange(0..<16, with: [0x11, 0x11, 0x4E, 0xF9, 0x00, 0xFC, 0x00, 0xD2, 0, 0, 0xFF, 0xFF, 0, 34, 0, 5])
        b.replaceSubrange(0xD2..<0xDC, with: [0x33, 0xFC, 0x00, 0xF0, 0x00, 0xDF, 0xF1, 0x80, 0x60, 0xF6])
        try? b.write(to: d.appendingPathComponent("green.rom"))
        let zip = Process()
        (zip.executableURL, zip.arguments, zip.currentDirectoryURL) = (URL(fileURLWithPath: "/usr/bin/python3"), ["-m", "zipfile", "-c", "Green.zip", "green.rom"], d)
        try? zip.run(); zip.waitUntilExit()
        m.change(to: MachineSetup())
        _ = m.switchOn()
        check("starts with AROS", m.fittedROM?.isBuiltIn == true)
        await wait(1)
        m.quickSave()
        m.open(d.appendingPathComponent("Green.zip"))
        check("adds a ROM from a ZIP", await until(5) { ROMAdder.shared.report?.found.count == 1 }, "\(ROMAdder.shared.report?.rejected.map(\.why) ?? []) \(m.error ?? "")")
        await wait(1)
        await shoot(.roms)
        check("the best there is now", AppSettings.roms.rom(for: m.setup)?.name == "Kickstart 1.3", AppSettings.roms.rom(for: m.setup)?.name ?? "")
        check("but not until it's restarted", m.fittedROM?.isBuiltIn == true)
        m.powerCycle()
        check("it runs", await until(5) { middle() == 0x00FF00 }, String(middle(), radix: 16))
        m.quickLoad()
        check("a state brings back its own ROM", m.fittedROM?.isBuiltIn == true && m.error == nil, m.error ?? "")
        m.change(to: MachineSetup())
        m.choose(rom: "aros")
        m.powerCycle()
        check("AROS can still be chosen", m.fittedROM?.isBuiltIn == true)
        m.choose(rom: "")
        for r in AppSettings.roms.kickstarts where !r.isBuiltIn { try? AppSettings.roms.remove(r) }
        ROMAdder.shared.clear()
        AppSettings.shared.romsNumber += 1
        check("and removed", AppSettings.roms.rom(for: m.setup)?.isBuiltIn == true)
        m.switchOff()
        Windows.close(.roms)
    }

    /// One program after another: each has to have the screen, and its name on the window.
    private static func turns() async {
        let m = Machine.shared
        let u = folder.appendingPathComponent("Red.s")
        try? red.write(to: u, atomically: true, encoding: .utf8)
        guard let copper = Included.all.first?.url else { return check("Copper's there", false) }
        // Copper's left when it's been going for a good while by its own clock.
        m.open(copper)
        m.host?.isUnlimited = true
        check("runs for a minute", await until(30) { (m.host?.published.seconds ?? 0) > 60 })
        m.host?.isUnlimited = false
        m.quickSave()
        m.switchOff()
        m.open(u)
        check("another program has the screen", await until(20) { isRed() })
        m.open(copper)
        check("starts from the beginning", await until(2) { m.host?.published.lights.contains(.starting) == true })
        m.quickLoad()
        await wait(0.7)
        let t = m.host?.published.seconds ?? 0
        await wait(1)
        let went = (m.host?.published.seconds ?? 0) - t
        check("goes on after loading a state", t > 60 && went > 0.7 && went < 1.5, "\(went) s in 1 s, at \(t)")
        check("the last program's picture has gone", !isRed())
        // The same for a disc, which there's nothing to wait for on.
        let blank = folder.appendingPathComponent("Blank.adf")
        _ = try? Amiga.command("new_disc", ["path": blank.path, "label": "Blank"])
        m.open(blank)
        m.host?.isUnlimited = true
        check("a disc runs for a minute", await until(30) { (m.host?.published.seconds ?? 0) > 60 })
        m.host?.isUnlimited = false
        m.quickSave()
        m.switchOff()
        m.open(blank)
        await wait(0.5)
        check("a disc starts from the beginning", (m.host?.published.seconds ?? 99) < 30, "\(m.host?.published.seconds ?? 0)")
        m.quickLoad()
        await wait(0.7)
        let t2 = m.host?.published.seconds ?? 0
        await wait(1)
        let went2 = (m.host?.published.seconds ?? 0) - t2
        check("a disc goes on after loading a state", t2 > 60 && went2 > 0.7 && went2 < 1.5, "\(went2) s in 1 s, at \(t2)")
        await functionKeysWork()
        await reopens()
        // A disc that's put in and started has its own name on the window.
        m.open(copper)
        m.insert(u)
        check("a disc that's put in isn't running yet", m.program?.path == copper.path)
        m.powerCycle()
        check("the window has the name of what's started", m.program?.path == u.path, m.title)
        check("and it starts", await until(20) { isRed() })
        m.open(copper)
        m.insert(u)
        var other = m.setup
        other.chip = 1024
        try? m.fit(other)
        check("the same when it's fitted out differently", m.program?.path == u.path, m.title)
        m.change(to: AmigaModel.named("a600").asSold)
        check("a new machine has nothing in it", await until(2) { m.program == nil && m.floppies.allSatisfy { $0 == nil } }, "\(m.title) \(m.floppies) \(m.error ?? "")")
        await wait(6)
        check("and doesn't start the last one's", !isRed())
        m.change(to: MachineSetup())
        m.switchOff()
    }

    private static func run() async {
        await wait(5)
        // (It goes when the Amiga's switched on.)
        check("opens", Windows.existing(.welcome)?.isVisible == true)
        await shoot(.welcome)
        await roms()
        await turns()
        let m = Machine.shared, keys = InputCenter.shared
        for p in Included.all { check("included: \(p.title)", p.url.flatMap { try? Amiga.command("look", ["path": $0.path]) } != nil) }

        // A program of its own, that's typed at.
        let source = folder.appendingPathComponent("Echo.s")
        try? echo.write(to: source, atomically: true, encoding: .utf8)
        m.open(source)
        check("switched on", await until(3) { m.isOn }, m.error ?? "")
        guard let h = m.host else { return }
        check("starts a program", await until(20) { screen().contains("Hello!") }, "\(Int(Double(h.published.now) / h.published.hz)) s of its time; \(screen().suffix(80))")
        check("at the right speed", await until(4) { abs(h.published.speed - 1) < 0.05 }, "\(h.published.speed)")
        await loadsLaterStates(h)
        for (code, c) in [(4, "h"), (34, "i")] as [(UInt16, String)] { keys.keyDown(code, characters: c, plain: c); await wait(0.07); keys.keyUp(code); await wait(0.07) }
        keys.keyDown(36, characters: "\r", plain: "\r"); await wait(0.07); keys.keyUp(36)
        check("the keyboard types", await until(3) { screen().contains("Said hi") }, screen().suffix(60).description)
        m.type("Printed by an Amiga\n")
        check("types text", await until(6) { screen().contains("Said Printed by an Amiga") }, screen().suffix(80).description)
        check("prints", await until(3) { PrintCentre.shared.pages.text(page: 0).contains("Printed by an Amiga") }, PrintCentre.shared.pages.text(page: 0))
        Windows.open(.printer); await wait(1); await shoot(.printer)
        try? PrintCentre.shared.pdf.write(to: folder.appendingPathComponent("Printout.pdf"))
        AppSettings.shared.keyboardJoystick = true
        keys.keyDown(126, characters: nil, plain: nil)
        check("the keyboard's joystick", keys.pressed.ports[1] == .up, "\(keys.pressed)")
        keys.releaseKeys()
        AppSettings.shared.keyboardJoystick = false

        // A disc.
        let disc = folder.appendingPathComponent("My Disc.adf")
        _ = try? Amiga.command("new_disc", ["path": disc.path, "label": "Mine"])
        m.insert(disc)
        check("puts in a disc", await until(2) { m.floppies.first??.name == "My Disc" }, "\(m.floppies) \(m.error ?? "")")
        m.disc(0, ["do": "write", "file": "Note", "text": "Written on a disc"])
        let saved = await until(8) { ((try? Amiga.command("look", ["path": disc.path])) as? JSON).map { "\($0)".contains("Note") } ?? false }
        check("a disc's saved to its file", saved, m.error ?? "")
        Windows.open(.disc); await wait(1.2); await shoot(.disc)
        // And a hard disc.
        let hard = folder.appendingPathComponent("Work.hdf")
        _ = try? Amiga.command("new_hard_disc", ["path": hard.path, "megabytes": 20, "label": "Work", "files": [source.path]])
        var s = m.setup
        s.hardDiscs = [MachineSetup.HardDisc(path: hard.path)]
        try? m.fit(s)
        check("fits a hard disc", m.setup.hardDiscs.count == 1 && m.isOn, m.error ?? "")
        check("the discs stay in", m.floppies.first??.name == "My Disc", "\(m.floppies)")
        for (i, t) in ConfigureWindow.pages.enumerated() { await shoot(ConfigureWindow.make(page: i), "configure-\(t)") }
        var draft = AmigaModel.named("a4000").asSold
        draft.fast = 8192
        await shoot(ConfigureWindow.make(page: 0, draft: draft), "configure-restart")
        let new = NewHardDisc.show { _ in }
        await wait(0.8)
        await shoot(new, as: "configure-new")
        new.close()
        Windows.open(.configure); await wait(0.6); check("the window to configure it", Windows.existing(.configure)?.isVisible == true && Windows.existing(.configure)?.title.contains("Configure") == true)

        // Each of the models.
        for a in AmigaModel.all {
            m.change(to: a.asSold)
            check("the \(a.title)", m.error == nil && m.isOn && m.setup.model == a.name, m.error ?? "")
            await wait(0.3)
            let halted = m.host?.published.lights.contains(.halted) ?? true
            check("  runs", !halted && (m.host?.published.now ?? 0) > 0)
        }
        _ = try? MyMachines.shared.add("Quick 1200", { var s = AmigaModel.named("a1200").asSold; (s.cpu, s.mhz, s.fast32) = ("68060", 50, 65536); return s }(), picture: m.host?.published.picture.image())
        _ = try? MyMachines.shared.add("The one I had", AmigaModel.named("a500").asSold)
        Windows.open(.machines); await wait(1); await shoot(.machines)
        for i in 0..<5 {
            let sheet = CreateMachine.show(page: i, over: Windows.existing(.machines)) { _ in }
            await wait(0.8)
            await shoot(sheet, as: i == 0 ? "machines-create" : "machines-create-\(i + 1)")
            sheet.close()
        }
        m.change(to: MachineSetup())

        // A program from the shelf.
        guard let demo = Included.all[0].url else { return }
        m.open(demo)
        check("the demo's a picture", await until(20) { Set(m.host?.published.picture.pixels ?? []).count > 60 }, "\(Set(m.host?.published.picture.pixels ?? []).count) colours \(m.error ?? "")")
        guard let h = m.host else { return check("still on", false) }
        await wait(3)
        await shoot(.console)
        if let i = m.renderer?.image(width: 1280, height: 960), let png = i.png { try? png.write(to: folder.appendingPathComponent("screen.png")) }
        AppSettings.shared.pictureSize = .everything; await wait(0.3); await shoot(.console, as: "console-everything")
        AppSettings.shared.pictureSize = .television
        m.toggleSpeed(); await wait(1.5)
        check("full speed is faster", h.published.speed > 2, "\(h.published.speed)")
        m.toggleSpeed()

        m.pause()
        await wait(0.1)
        let at = h.published.now
        await wait(0.3)
        check("pauses", h.published.now == at)
        m.quickSave()
        check("saves a state", FileManager.default.fileExists(atPath: m.quickURL(1).path), m.error ?? "")
        m.resume(); await wait(1); m.pause()
        m.quickLoad()
        await wait(0.2)
        check("loads a state", m.host?.published.now == at, "\(m.host?.published.now ?? 0) and \(at) \(m.error ?? "")")
        m.resume(); await wait(2)
        let before = m.host?.published.now ?? 0
        m.rewind(1)
        await wait(0.05)
        check("rewinds", (m.host?.published.now ?? 0) < before)

        m.toggleRecording()
        await wait(1.5)
        let movie = m.recording
        m.toggleRecording()
        await wait(1.5)
        let size = movie.flatMap { try? FileManager.default.attributesOfItem(atPath: $0.path)[.size] as? Int } ?? 0
        check("records a movie", size > 10_000, "\(size) bytes")
        m.screenshot()
        check("no error so far", m.error == nil, m.error ?? "")

        m.debug(demo)
        let d = m.debugger
        check("stops at the start of a program", await until(20) { m.paused && d.lines.contains { $0.current } }, m.stopReason ?? "")
        await wait(0.5)
        check("the debugger has code and source", d.lines.count > 10 && d.lines.contains { $0.file != nil }, "\(d.lines.count) lines")
        let pc = d.pc
        d.step("into")
        check("steps", await until(2) { m.paused && d.pc != pc }, hexa(d.pc))
        let next = d.pc
        await wait(0.3)
        d.goBack("back")
        check("steps back", await until(2) { d.pc == pc }, "\(hexa(d.pc)) and \(hexa(pc))")
        Windows.open(.debugger)
        await wait(0.7)
        // By their keys, which only differ by Shift.
        press("step-into", "F7", in: .debugger)
        check("F7 steps into", await until(2) { m.paused && d.pc == next }, "\(hexa(d.pc)) and \(hexa(next))")
        await wait(0.3)
        press("step-back", "<Shift>F7", in: .debugger)
        check("and ⇧F7 back", await until(2) { m.paused && d.pc == pc }, "\(hexa(d.pc)) and \(hexa(pc))")
        await wait(0.3)
        let frame = m.host?.published.now ?? 0
        press("step-frame", "F9", in: .debugger)
        check("and F9 goes on a frame", await until(2) { m.paused && (m.host?.published.now ?? 0) > frame + 1000 }, "\((m.host?.published.now ?? 0) - frame) clocks")
        await wait(0.3)
        d.run("add_breakpoint", ["address": "Wave"])
        d.run("add_breakpoint", ["kind": "write", "address": "$dff058", "condition": "d7 == 40"])
        m.resume()
        check("stops at a breakpoint", await until(4) { m.paused && d.breakpoints.contains { $0.hits > 0 } }, m.stopReason ?? "")
        await wait(0.3)
        await shoot(.debugger)
        d.run("add_breakpoint", ["kind": "interrupt"])
        for (which, names) in zip(DebuggerWindow.tabs, [["Memory", "Log", "Trace", "Profile"], ["CPU", "Breaks", "Stack", "Hardware"]]) {
            for i in 1..<4 { which.group.selected = i; await wait(0.8); await shoot(.debugger, as: "debugger-\(names[i].lowercased())") }
        }
        d.run("delete_breakpoint", ["all": true])
        await wait(0.3)
        check("no debugger errors", d.error == nil, d.error ?? "")
        m.resume()
        await wait(1)
        for t in ChipsWindow.Tab.allCases where t != .system && t != .sprites { await shoot(ChipsWindow.make(t), "chips-\(t.rawValue.lowercased())") }
        for w in [Windows.ID.chips, .graphics, .library, .agentSetup, .agentLog, .whatsNew] {
            Windows.open(w)
            await wait(1.2)
            await shoot(w)
        }
        if let lines = Included.all.last?.url {
            m.open(lines)
            await wait(0.5)
            _ = await until(20) { !m.lights.contains(.starting) }
            await wait(2)
            await shoot(.console, as: "console-window")
            await shoot(ChipsWindow.make(.system), "chips-system")
        }
        if let meteors = Included.all[1].url {
            m.open(meteors)
            await wait(0.5)
            _ = await until(20) { m.host?.published.lights.contains(.starting) == false }
            await wait(4)
            await shoot(ChipsWindow.make(.sprites), "chips-sprites")
        }
        await shoot(LibraryWindow.make(shelf: 1), "library-included")
        await shoot(LibraryWindow.make(shelf: 2), "library-classics")
        // (They go in front of the window that's in use: not a narrow one.)
        for w in [Windows.ID.agentSetup, .agentLog, .whatsNew] { Windows.close(w) }
        Windows.open(.console)
        await wait(0.5)
        for p in ["general", "picture", "keyboard", "controllers"] {
            SettingsWindow.show(p)
            await wait(0.8)
            if let d = SettingsWindow.open { await shoot(d, as: "settings-\(p)") } else { check("window settings-\(p)", false) }
        }
        SettingsWindow.open?.close()
        m.open(disc)
        await wait(3)
        m.switchOff()
        check("switches off", !m.isOn)
        let kept = FileManager.default.enumerator(at: AppSettings.folder("States"), includingPropertiesForKeys: nil)?.compactMap { ($0 as? URL)?.lastPathComponent } ?? []
        check("only states that were asked for are kept", !kept.contains { $0.hasPrefix("Resume") }, "\(kept)")
    }
}
