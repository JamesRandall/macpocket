import PocketKit
import SwiftUI

/// What's in the slot: what the cartridge says about itself, and what it's kept.
struct CartridgeWindow: View {
    @State private var machine = Machine.shared
    @State private var clearing = false

    var body: some View {
        Group {
            if let c = machine.cartridge {
                let j = c.json, saved = machine.savedSize
                Form {
                    Section("Cartridge") {
                        LabeledContent("Calls itself", value: words(j["title"]))
                        LabeledContent("Made for", value: j["colour"] as? Bool == true ? "The colour console" : "The grey console, and the colour one")
                        LabeledContent("Code", value: words(j["code"]))
                        LabeledContent("Version", value: "\(j["version"] as? Int ?? 0)")
                        LabeledContent("Says", value: words(j["licence"]))
                        LabeledContent("File") { Button(c.url.lastPathComponent) { NSWorkspace.shared.activateFileViewerSelecting([c.url]) }.buttonStyle(.link).help("Show in Finder") }
                    }
                    Section("Inside") {
                        LabeledContent("ROM", value: size(j["size"] as? Int ?? 0))
                        LabeledContent("Flash", value: "\(j["megabits"] as? Int ?? 0) megabits, in \((j["chips"] as? Int ?? 0) > 0x20_0000 ? "two chips" : "one chip")")
                        LabeledContent("Starts at", value: String(format: "$%06X", j["start"] as? Int ?? 0))
                    }
                    Section {
                        if saved == 0 {
                            Text("Nothing’s been saved in this one yet.").foregroundStyle(.secondary)
                        } else {
                            LabeledContent("Kept in", value: machine.ramURL(c.url).lastPathComponent)
                            HStack {
                                Button("Save a Copy…") { machine.exportRAM() }
                                Spacer()
                                Button("Clear…", role: .destructive) { clearing = true }
                            }
                        }
                        Button("Load a Saved Game…") { machine.importRAM() }
                    } header: { Text("Saved Games") } footer: {
                        Text("A cartridge saves by writing over part of itself. MacPocket keeps what’s been written in a file of its own, and never touches the ROM.").foregroundStyle(.secondary)
                    }
                }.formStyle(.grouped)
            } else {
                ContentUnavailableView("No cartridge", systemImage: "gamecontroller", description: Text("Put one in, and this is where to see what’s inside it."))
            }
        }
        .frame(minWidth: 460, minHeight: 420)
        .navigationTitle(machine.isOn ? machine.title : "Cartridge")
        .toolbar { Button { NSWorkspace.shared.open(Machine.savesFolder) } label: { Label("Saves Folder", systemImage: "folder") }.help("Show every game’s saves in the Finder") }
        .confirmationDialog("Clear what this cartridge has saved?", isPresented: $clearing) { Button("Clear", role: .destructive) { machine.clearRAM() } } message: { Text("Every saved game in it is lost, and it’s switched off and on. This can’t be undone.") }
    }
    private func words(_ v: Any?) -> String { (v as? String ?? "").trimmingCharacters(in: .whitespaces) }
    private func size(_ n: Int) -> String { Int64(n).formatted(.byteCount(style: .memory)) }
}
