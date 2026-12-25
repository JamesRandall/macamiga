import AmigaKit
import SwiftUI

// The ROMs window: a drop zone that finds Kickstarts in whatever lands on it, what it
// found, and the ROMs there are. (After MacArch's.)

/// Adding ROMs, and what came of it.
@MainActor
@Observable
final class ROMAdder {
    static let shared = ROMAdder()
    private(set) var report: ROMLibrary.Report?
    private(set) var adding = false
    private(set) var times = 0

    @discardableResult
    func add(_ urls: [URL]) async -> ROMLibrary.Report {
        adding = true
        let r = await Task.detached(priority: .userInitiated) { AppSettings.roms.add(urls) }.value
        (adding, report) = (false, r)
        times += 1
        AppSettings.shared.romsNumber += 1
        return r
    }
    func choose() async {
        let p = NSOpenPanel()
        (p.canChooseDirectories, p.canChooseFiles, p.allowsMultipleSelection, p.prompt) = (true, true, true, "Add")
        p.message = "Choose Kickstart ROMs, folders of them, or ZIP or LHA archives (and the rom.key, for Amiga Forever’s)"
        if p.runModal() == .OK { await add(p.urls) }
    }
    func clear() { report = nil }
}

/// Drop ROM files, folders or archives here (or choose them).
struct ROMDropZone: View {
    @State private var adder = ROMAdder.shared
    @State private var targeted = false
    var body: some View {
        HStack(spacing: 16) {
            Image(systemName: adder.adding ? "magnifyingglass" : "memorychip").font(.system(size: 34, weight: .thin)).frame(width: 44)
                .foregroundStyle(targeted ? AnyShapeStyle(.tint) : AnyShapeStyle(.secondary))
                .symbolEffect(.bounce, value: adder.times)
            VStack(alignment: .leading, spacing: 4) {
                Text(adder.adding ? "Looking for ROMs…" : targeted ? "Drop to add" : "Drop Kickstart ROMs here").font(.headline)
                Text("ROM images, both halves of a pair of chips, a folder of them, or a ZIP or LHA archive. Amiga Forever’s need their rom.key as well.")
                    .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 0)
            Button("Choose…") { Task { await adder.choose() } }.controlSize(.large)
        }
        .padding(20)
        .background(RoundedRectangle(cornerRadius: 18, style: .continuous).fill(targeted ? AnyShapeStyle(.tint.opacity(0.16)) : AnyShapeStyle(Color.primary.opacity(0.04))))
        .overlay(RoundedRectangle(cornerRadius: 18, style: .continuous).strokeBorder(style: StrokeStyle(lineWidth: targeted ? 2.5 : 1.5, dash: [9, 7])).foregroundStyle(targeted ? AnyShapeStyle(.tint) : AnyShapeStyle(Color.secondary.opacity(0.55))))
        .contentShape(Rectangle())
        .animation(.easeOut(duration: 0.15), value: targeted)
        .dropDestination(for: URL.self) { u, _ in Task { await adder.add(u) }; return true } isTargeted: { targeted = $0 }
        .accessibilityElement(children: .contain).accessibilityLabel("Drop Kickstart ROMs here")
    }
}

/// What the last lot had in it: ROMs, and anything that wasn't one, with the reason.
struct ROMResults: View {
    @State private var adder = ROMAdder.shared
    var body: some View {
        if let r = adder.report {
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    Text(r.summary).font(.subheadline.weight(.semibold))
                    Spacer()
                    Button { withAnimation { adder.clear() } } label: { Image(systemName: "xmark.circle.fill") }.buttonStyle(.borderless).foregroundStyle(.secondary).help("Dismiss")
                }
                ForEach(r.found) { f in line(f.name, (f.had ? "Already in your ROMs" : "Added") + " · from \(f.origin)") { ROMTrust(known: f.known, sound: f.sound) } }
                ForEach(r.rejected) { x in line(x.name, x.why) { Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange) } }
            }
            .padding(14).background(Color.primary.opacity(0.07), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
        }
    }
    private func line(_ a: String, _ b: String, @ViewBuilder _ icon: () -> some View) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            icon()
            VStack(alignment: .leading, spacing: 1) {
                Text(a).font(.callout.weight(.medium)).lineLimit(1).truncationMode(.middle)
                Text(b).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

/// A dump that's known to be good, one that reads properly, or a damaged one.
struct ROMTrust: View {
    let known: Bool, sound: Bool
    var body: some View {
        Image(systemName: known ? "checkmark.seal.fill" : sound ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
            .foregroundStyle(known ? Color.green : sound ? .blue : .orange)
            .help(known ? "A known good dump" : sound ? "Its checksum’s right, though it isn’t a dump MacAmiga knows" : "Its checksum’s wrong: it may be damaged")
    }
}

struct ROMsWindow: View {
    @State private var machine = Machine.shared
    @State private var settings = AppSettings.shared
    @State private var adder = ROMAdder.shared
    @State private var error: String?

    var body: some View {
        let _ = settings.romsNumber
        let roms = AppSettings.roms, setup = machine.setup, model = setup.info
        VStack(alignment: .leading, spacing: 14) {
            ROMDropZone()
            ROMResults()
            HStack(alignment: .firstTextBaseline) {
                Text("ROM for the \(model.title)").font(.headline)
                Spacer()
                Button("Show in Finder") { NSWorkspace.shared.open(roms.folder) }.buttonStyle(.link)
            }
            ScrollView {
                VStack(spacing: 8) {
                    card(nil, "Automatic", "The best there is for the \(model.title): \(roms.best(for: model)?.name ?? "none")") { Image(systemName: "wand.and.stars").foregroundStyle(.tint) }
                    ForEach(roms.kickstarts) { r in
                        card(r, r.name, caption(r, model), warns: !r.suits(model)) { if r.isBuiltIn { Image(systemName: "gift").foregroundStyle(.secondary) } else { ROMTrust(known: r.known, sound: r.sound) } }
                    }
                    ForEach(roms.extended) { r in extended(r) }
                }
            }
            Text("Each model remembers its own choice. ROMs you add are copied into MacAmiga’s own folder, so the originals can go anywhere afterwards.")
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
        .padding(20)
        .frame(minWidth: 560, minHeight: 480)
        .safeAreaInset(edge: .bottom, spacing: 0) { restartBar }
        .animation(.snappy(duration: 0.25), value: adder.times)
        .alert("That didn’t work", isPresented: Binding(get: { error != nil }, set: { if !$0 { error = nil } })) {} message: { Text(error ?? "") }
    }

    /// The Amiga goes on with the ROM it was switched on with until it's told otherwise.
    @ViewBuilder private var restartBar: some View {
        if machine.isOn, let now = machine.fittedROM, let next = AppSettings.roms.rom(for: machine.setup), now.id != next.id {
            HStack(spacing: 12) {
                Image(systemName: "exclamationmark.arrow.circlepath").font(.title2).foregroundStyle(.orange)
                VStack(alignment: .leading, spacing: 2) {
                    Text("The Amiga’s still running \(now.name)").font(.headline)
                    Text("Restarting is as switching off and on. Discs stay in their drives.").font(.callout).foregroundStyle(.secondary)
                }
                Spacer()
                Button("Restart with \(next.name)") { attempt { try machine.fit(machine.setup, borrowed: machine.isBorrowed); Windows.open(.console) } }.buttonStyle(.borderedProminent).keyboardShortcut(.defaultAction)
            }
            .padding(.horizontal, 20).padding(.vertical, 12)
            .background(.bar).overlay(alignment: .top) { Divider() }
        }
    }
    private func attempt(_ f: () throws -> Void) { do { try f() } catch { self.error = error.localizedDescription } }

    private func card(_ r: ROMLibrary.ROM?, _ title: String, _ detail: String, warns: Bool = false, @ViewBuilder _ icon: () -> some View) -> some View {
        let id = r?.id ?? "", selected = machine.setup.rom == id
        return Button { machine.choose(rom: id) } label: {
            HStack(spacing: 12) {
                Image(systemName: selected ? "largecircle.fill.circle" : "circle").font(.title3).foregroundStyle(selected ? AnyShapeStyle(.tint) : AnyShapeStyle(.secondary))
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) { Text(title).font(.body.weight(.medium)); icon().font(.caption) }
                    Text(detail).font(.caption).foregroundStyle(warns ? AnyShapeStyle(.orange) : AnyShapeStyle(.secondary))
                }
                Spacer(minLength: 0)
                if let r, !r.isBuiltIn { bin(r) }
            }
            .padding(.horizontal, 14).padding(.vertical, 10).contentShape(Rectangle())
            .background(selected ? AnyShapeStyle(.tint.opacity(0.14)) : AnyShapeStyle(Color.primary.opacity(0.04)), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(selected ? AnyShapeStyle(.tint.opacity(0.7)) : AnyShapeStyle(Color.clear), lineWidth: 1.5))
        }
        .buttonStyle(.plain)
        .contextMenu { if let r, !r.isBuiltIn { Button("Show in Finder") { NSWorkspace.shared.activateFileViewerSelecting([r.url]) }; Button("Move to Trash") { remove(r) } } }
    }
    private func extended(_ r: ROMLibrary.ROM) -> some View {
        HStack(spacing: 12) {
            Image(systemName: "puzzlepiece.extension").font(.title3).foregroundStyle(.secondary)
            VStack(alignment: .leading, spacing: 2) { Text(r.name).font(.body.weight(.medium)); Text("\(r.id) · used with the ROM it goes with").font(.caption).foregroundStyle(.secondary) }
            Spacer(minLength: 0)
            bin(r)
        }.padding(.horizontal, 14).padding(.vertical, 10)
    }
    private func bin(_ r: ROMLibrary.ROM) -> some View {
        Button { remove(r) } label: { Image(systemName: "trash") }.buttonStyle(.borderless).help("Remove (MacAmiga’s copy goes to the Trash)")
    }
    private func remove(_ r: ROMLibrary.ROM) {
        attempt { try AppSettings.roms.remove(r) }
        if machine.setup.rom == r.id { machine.choose(rom: "") }
        settings.romsNumber += 1
    }
    private func caption(_ r: ROMLibrary.ROM, _ m: AmigaModel) -> String {
        if r.isBuiltIn { return "Built in, and free. For every model, but it doesn’t run everything a Kickstart does" }
        let l = AmigaModel.all.filter { r.suits($0) }.map(\.short)
        return ["\(r.version).\(r.revision)", "\(r.size / 1024)K", r.suits(m) ? l.joined(separator: ", ") : "Not for the \(m.title): it’s for \(l.joined(separator: ", "))"].joined(separator: " · ")
    }
}
