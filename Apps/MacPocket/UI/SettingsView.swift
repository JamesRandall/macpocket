import GameController
import PocketKit
import SwiftUI
import UniformTypeIdentifiers

struct SettingsView: View {
    var body: some View {
        TabView {
            Tab("General", systemImage: "gearshape") { GeneralSettings() }
            Tab("Picture & Sound", systemImage: "rectangle.inset.filled") { PictureSettings() }
            Tab("BIOS", systemImage: "memorychip") { BIOSSettings() }
            Tab("Controllers", systemImage: "gamecontroller") { ControllerSettings() }
        }
        .frame(width: 580)
    }
}

private struct GeneralSettings: View {
    @State private var s = AppSettings.shared
    @AppStorage(LaunchScreen.key, store: AppSettings.store) private var launch = LaunchScreen.preference
    var body: some View {
        Form {
            Picker("When MacPocket opens, show", selection: $launch) { ForEach(LaunchScreen.allCases) { Text($0.title).tag($0) } }
            Section("Console") {
                Picker(selection: $s.model) { Text("Neo Geo Pocket Color").tag("colour"); Text("Neo Geo Pocket, in greys").tag("grey") } label: { Text("Model") }
                Picker(selection: $s.theme) { ForEach(Array(ConsoleSetup.themes.enumerated()), id: \.offset) { Text($1).tag($0) } } label: { Text("Grey games in"); Text("The colours for a grey game on the colour console.") }.disabled(s.model == "grey")
                Picker(selection: $s.language) { Text("English").tag("english"); Text("Japanese").tag("japanese") } label: { Text("Language"); Text("Many games have both, and go by this. Changing any of these starts the game again.") }
            }
            .onChange(of: [s.model, s.language, String(s.theme)]) { Machine.shared.setupChanged() }
            Section("Running") {
                Toggle(isOn: $s.rewindEnabled) { Text("Rewind"); Text("Keeps the last minute, to go back to and for the debugger’s backwards steps.") }.onChange(of: s.rewindEnabled) { Machine.shared.optionsChanged() }
                Toggle("Pause when MacPocket’s in the background", isOn: $s.pauseInBackground)
            }
            Section("AI Agents") {
                Toggle(isOn: $s.servesAgents) { Text("Let agents attach"); Text("Programs on this Mac, run by you, can work the console with MCP. Changes when MacPocket next opens.") }
            }
        }.formStyle(.grouped).fixedSize(horizontal: false, vertical: true)
    }
}

struct PictureSettings: View {
    @State private var s = AppSettings.shared
    var body: some View {
        Form {
            Section {
                Picker("Style", selection: $s.displayStyle) { ForEach(DisplayStyle.allCases) { Text($0.name).tag($0) } }.pickerStyle(.segmented)
            } header: { Text("Picture") } footer: { Text("LCD looks as the console’s own screen did: dots with a little space between, and soft colours; or on the grey console, dark ink on a pale back.").foregroundStyle(.secondary) }
            Section("Sound") {
                Slider(value: $s.volume, in: 0...1) { Text("Volume") } minimumValueLabel: { Image(systemName: "speaker") } maximumValueLabel: { Image(systemName: "speaker.wave.3") }
                    .onChange(of: s.volume) { Machine.shared.applyVolume() }
                Toggle("Mute", isOn: $s.muted).onChange(of: s.muted) { Machine.shared.applyVolume() }
            }
        }.formStyle(.grouped).fixedSize(horizontal: false, vertical: true)
    }
}

struct ControllerSettings: View {
    @State private var s = AppSettings.shared
    @State private var waiting: KeyAction?
    @State private var monitor: Any?
    @State private var connected: [String] = []
    private let columns = [GridItem(.flexible(), spacing: 20), GridItem(.flexible())]

    var body: some View {
        Form {
            Section {
                LabeledContent("Connected", value: connected.isEmpty ? "None: the keyboard’s all there is" : connected.joined(separator: ", "))
            } header: { Text("Controllers") } footer: { Text("Any controller that works with your Mac works here. Its pad or its left stick is the console’s stick; Menu is Option.").foregroundStyle(.secondary) }
            Section {
                LazyVGrid(columns: columns, spacing: 6) {
                    ForEach(KeyAction.allCases) { a in
                        HStack {
                            Text(a.name)
                            Spacer()
                            Button(waiting == a ? "Press a key…" : keys(a)) { wait(a) }.frame(minWidth: 90).foregroundStyle(waiting == a ? Color.accentColor : .primary)
                        }.font(.callout)
                    }
                }
            } header: { HStack { Text("Keyboard"); Spacer(); Button("Restore Defaults") { s.keyMap = KeyAction.standard } } } footer: { Text("Delete clears a key.").foregroundStyle(.secondary) }
        }
        .formStyle(.grouped).frame(height: 420)
        .onAppear { list() }
        .onReceive(NotificationCenter.default.publisher(for: .GCControllerDidConnect)) { _ in list() }
        .onReceive(NotificationCenter.default.publisher(for: .GCControllerDidDisconnect)) { _ in list() }
        .onDisappear { stop() }
    }
    private func list() { connected = GCController.controllers().map { $0.vendorName ?? "Controller" } }
    private func keys(_ a: KeyAction) -> String {
        let k = s.keyMap.filter { $0.value == a }.keys.sorted().map(KeyAction.keyName)
        return k.isEmpty ? "—" : k.joined(separator: ", ")
    }
    private func wait(_ a: KeyAction) {
        stop()
        waiting = a
        monitor = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .flagsChanged]) { e in
            if e.type == .flagsChanged, e.modifierFlags.isDisjoint(with: [.shift, .control, .option]) { return e }
            var m = s.keyMap.filter { $0.value != a }
            if e.keyCode != 51 { m[e.keyCode] = a }
            if e.keyCode != 53 { s.keyMap = m }
            stop()
            return nil
        }
    }
    private func stop() { if let monitor { NSEvent.removeMonitor(monitor) }; monitor = nil; waiting = nil }
}

struct BIOSSettings: View {
    @State private var s = AppSettings.shared
    @State private var list: [String] = []
    @State private var error: String?
    var body: some View {
        Form {
            Section {
                Picker("BIOS", selection: Binding(get: { s.bios }, set: { s.bios = $0; Machine.shared.setupChanged() })) {
                    VStack(alignment: .leading) { Text("MacPocket’s own"); Text("Written for MacPocket, and part of it").font(.caption).foregroundStyle(.secondary) }.tag("")
                    ForEach(list, id: \.self) { Text($0).tag($0) }
                }.pickerStyle(.radioGroup).labelsHidden()
                Button("Add a BIOS…") { choose() }
                if let error { Text(error).foregroundStyle(.red) }
            } header: { Text("The Console’s BIOS") } footer: {
                Text("Games run on MacPocket’s own, which does what the console’s does. SNK’s can’t be included, but if you have a console you can copy its BIOS to a file and add it here. It’ll ask for the language and the date as a new console does. Changing it starts the game again.").foregroundStyle(.secondary)
            }
        }
        .formStyle(.grouped).fixedSize(horizontal: false, vertical: true)
        .onAppear { list = s.bioses }
        .dropDestination(for: URL.self) { u, _ in u.first.map(add); return true }
    }
    private func choose() {
        let p = NSOpenPanel()
        p.message = "Choose a Neo Geo Pocket BIOS: a 64K file"
        if p.runModal() == .OK, let u = p.url { add(u) }
    }
    private func add(_ u: URL) {
        do { try s.addBIOS(u); list = s.bioses; error = nil; Machine.shared.setupChanged() } catch { self.error = error.localizedDescription }
    }
}
