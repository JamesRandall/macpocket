import PocketKit
import CGtk
import Foundation

/// What's in the slot: what the cartridge says about itself, and what it's kept.
@MainActor
enum CartridgeWindow {
    private static var m: Machine { .shared }

    static func make() -> Window {
        let bin = Bin()
        let bar = HeaderBar().end(Button(icon: "folder-symbolic") { Platform.open(Machine.savesFolder) }.tooltip("Show every game’s saves"))
        let w = toolWindow("Cartridge", 560, 680, header: bar, bin.expand())
        w.track {
            w.title = m.isOn ? m.title : "Cartridge"
            bin.child = m.cartridge.map(page) ?? StatusPage(icon: "applications-games-symbolic", title: "No cartridge", description: "Put one in, and this is where to see what’s inside it.")
        }
        return w
    }

    private static func fact(_ n: String, _ v: String) -> ActionRow { ActionRow(n, subtitle: v).property().subtitleSelectable() }

    private static func page(_ c: Machine.Cartridge) -> Widget {
        let j = c.json
        return PreferencesPage {
            PreferencesGroup(title: "Cartridge") {
                fact("Calls itself", words(j["title"]))
                fact("Made for", j["colour"] as? Bool == true ? "The colour console" : "The grey console, and the colour one")
                fact("Code", words(j["code"]))
                fact("Version", "\(j["version"] as? Int ?? 0)")
                fact("Says", words(j["licence"]))
                fact("File", c.url.lastPathComponent).suffix(Button(icon: "folder-open-symbolic") { Platform.reveal(c.url) }.style("flat").align(vertical: GTK_ALIGN_CENTER).tooltip("Show in Files"))
            }
            PreferencesGroup(title: "Inside") {
                fact("ROM", size(j["size"] as? Int ?? 0))
                fact("Flash", "\(j["megabits"] as? Int ?? 0) megabits, in \((j["chips"] as? Int ?? 0) > 0x20_0000 ? "two chips" : "one chip")")
                fact("Starts at", String(format: "$%06X", j["start"] as? Int ?? 0))
            }
            saved(c)
        }
    }
    /// What it's kept, which can change as it's played.
    private static func saved(_ c: Machine.Cartridge) -> PreferencesGroup {
        let none = ActionRow("Nothing’s been saved in this one yet."), kept = fact("Kept in", m.ramURL(c.url).lastPathComponent)
        let copy = ButtonRow("Save a Copy…") { m.exportRAM() }
        let clear = ButtonRow("Clear…") {
            Ask.confirm("Clear what this cartridge has saved?", "Every saved game in it is lost, and it’s switched off and on. This can’t be undone.", "_Clear") { m.clearRAM() }
        }
        clear.style("destructive-action")
        let g = PreferencesGroup(title: "Saved Games", description: "A cartridge saves by writing over part of itself. \(App.name) keeps what’s been written in a file of its own, and never touches the ROM.") {
            none
            kept
            copy
            ButtonRow("Load a Saved Game…") { m.importRAM() }
            clear
        }
        g.track {
            let any = m.savedSize > 0
            none.isVisible = !any
            for w in [kept, copy, clear] as [Widget] { w.isVisible = any }
        }
        return g
    }
    private static func words(_ v: Any?) -> String { (v as? String ?? "").trimmingCharacters(in: .whitespaces) }
    static func size(_ n: Int) -> String { n >= 1 << 20 ? "\((Double(n) / Double(1 << 20)).formatted(.number.precision(.fractionLength(0...1)))) MB" : n >= 1024 ? "\(n / 1024) KB" : "\(n) bytes" }
}
