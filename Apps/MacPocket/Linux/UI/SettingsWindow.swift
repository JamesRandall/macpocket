import PocketKit
import CGtk
import Foundation

@MainActor
enum SettingsWindow {
    private static var s: AppSettings { .shared }
    private static var m: Machine { .shared }
    private(set) static var open: Dialog?

    static func show(_ page: String = "general") {
        if open != nil { return }
        let pages = ViewStack().add(general(), name: "general", title: "General", icon: "preferences-system-symbolic")
            .add(picture(), name: "picture", title: "Picture & Sound", icon: "video-display-symbolic").add(controllers(), name: "controllers", title: "Controllers", icon: "input-gaming-symbolic")
            .add(bios(), name: "bios", title: "BIOS", icon: "application-x-firmware-symbolic")
        pages.visible = page
        let d = Dialog(title: "Preferences", content: ToolbarView(content: pages).top(HeaderBar(title: pages.switcher(narrow: true))), width: 740, height: 620)
        open = d
        d.onClosed { open = nil }
        d.present(over: Ask.parent)
    }

    /// A switch for a setting, that follows it wherever it's changed.
    static func toggle(_ title: String, _ about: String? = nil, _ path: ReferenceWritableKeyPath<AppSettings, Bool>, _ then: @escaping () -> Void = {}) -> SwitchRow {
        let r = SwitchRow(title, subtitle: about, isOn: s[keyPath: path]) { if s[keyPath: path] != $0 { s[keyPath: path] = $0; then() } }
        r.track { r.isOn = s[keyPath: path] }
        return r
    }
    static func pick<T: Equatable>(_ title: String, _ about: String? = nil, _ all: [(T, String)], _ path: ReferenceWritableKeyPath<AppSettings, T>, _ then: @escaping () -> Void = {}) -> ComboRow {
        let r = ComboRow(title, subtitle: about, items: all.map(\.1), selected: all.firstIndex { $0.0 == s[keyPath: path] } ?? 0) { if s[keyPath: path] != all[$0].0 { s[keyPath: path] = all[$0].0; then() } }
        linux_preferences_combo_row_full_labels(cast(r.widget))
        r.track { r.selected = all.firstIndex { $0.0 == s[keyPath: path] } ?? 0 }
        return r
    }
    private static func general() -> Widget {
        let all = LaunchScreen.allCases
        return PreferencesPage {
            PreferencesGroup {
                ComboRow("When \(App.name) opens, show", items: all.map(\.title), selected: all.firstIndex(of: LaunchScreen.preference) ?? 0) { AppSettings.store.set(all[$0].rawValue, forKey: LaunchScreen.key) }
                Updates.row()
            }
            console()
            PreferencesGroup(title: "Running") {
                toggle("Rewind", "Keeps the last minute, to go back to and for the debugger’s backwards steps.", \.rewindEnabled) { m.optionsChanged() }
                toggle("Pause when \(App.name)’s in the background", nil, \.pauseInBackground)
            }
            PreferencesGroup(title: "AI Agents") {
                toggle("Let agents attach", "Programs on this computer, run by you, can work the console with MCP. Changes when \(App.name) next opens.", \.servesAgents)
            }
        }
    }

    /// Which console it is, and what was chosen when it was first switched on.
    private static func console() -> Widget {
        let changed = { m.setupChanged() }
        let greys = pick("Grey games in", "The colours for a grey game on the colour console.", Array(ConsoleSetup.themes.enumerated()).map { ($0.offset, $0.element) }, \.theme, changed)
        greys.track { greys.isEnabled = s.model != "grey" }
        return PreferencesGroup(title: "Console", description: "Changing any of these starts the game again.") {
            pick("Model", nil, [("colour", "Neo Geo Pocket Color"), ("grey", "Neo Geo Pocket, in greys")], \.model, changed)
            greys
            pick("Language", "Many games have both, and go by this.", [("english", "English"), ("japanese", "Japanese")], \.language, changed)
        }
    }

    private static func bios() -> Widget {
        let group = PreferencesGroup(title: "The Console’s BIOS", description: "Games run on \(App.name)’s own, which does what the console’s does. SNK’s can’t be included, but if you have a console you can copy its BIOS to a file and add it here. It’ll ask for the language and the date as a new console does. Changing it starts the game again.")
        var rows: [Widget] = []
        func list() {
            rows.forEach(group.remove)
            var first: CheckButton?
            rows = ([""] + s.bioses).map { b in
                let c = CheckButton("", isOn: b.isEmpty ? s.biosFile == nil : s.bios == b) { if $0, s.bios != b { s.bios = b; m.setupChanged() } }.align(vertical: GTK_ALIGN_CENTER)
                if let first { gtk_check_button_set_group(cast(c.widget), cast(first.widget)) } else { first = c }
                let r = ActionRow(b.isEmpty ? "\(App.name)’s own" : b, subtitle: b.isEmpty ? "Written for \(App.name), and part of it" : nil).prefix(c)
                adw_action_row_set_activatable_widget(cast(r.widget), c.widget)
                return r
            }
            rows.forEach(group.add)
        }
        let note = ActionRow("").style("error").visible(false)
        func add(_ u: URL) {
            do { try s.addBIOS(u); list(); note.isVisible = false; m.setupChanged() } catch { note.setTitle(error.localizedDescription); note.isVisible = true }
        }
        list()
        let page = PreferencesPage {
            group
            PreferencesGroup { note; ButtonRow("Add a BIOS…", icon: "list-add-symbolic") { Platform.choose([], "Choose a Neo Geo Pocket BIOS: a 64K file", add) } }
        }
        page.onDropFiles { u, _, _ in u.first.map(add); return true }
        return page
    }

    private static func picture() -> Widget {
        let volume = Scale(value: s.volume, range: 0...1, step: 0.05) { s.volume = $0; m.applyVolume() }.drawValue(false).size(width: 240).accessibleLabel("Volume")
        return PreferencesPage {
            PreferencesGroup(title: "Picture", description: "LCD looks as the console’s own screen did: dots with a little space between, and soft colours; or on the grey console, dark ink on a pale back.") {
                pick("Style", nil, DisplayStyle.allCases.map { ($0, $0.name) }, \.displayStyle)
            }
            PreferencesGroup(title: "Sound") {
                ActionRow("Volume").suffix(volume)
                toggle("Mute", nil, \.muted) { m.applyVolume() }
            }
        }
    }

    private static func controllers() -> Widget {
        let connected = ActionRow("Connected")
        connected.track { let n = InputCenter.shared.names; connected.subtitle = n.isEmpty ? "None: the keyboard’s all there is" : n.joined(separator: ", ") }
        return PreferencesPage {
            PreferencesGroup(title: "Controllers", description: "Any controller that works with your computer works here. Its pad or its left stick is the console’s stick; Start is Option.") { connected }
            PreferencesGroup(title: "Keyboard", description: "Click a key to change it. Backspace clears it, and Esc leaves it as it was.") { KeyRows.make(KeyAction.allCases) }.headerSuffix(Button("Restore Defaults") { s.keyMap = KeyAction.standard }.style("flat"))
        }
    }
}

/// Which keys do what, to change.
@MainActor
enum KeyRows {
    private static var s: AppSettings { .shared }
    static func make(_ all: [KeyAction]) -> [Widget] { all.map(row) }
    private static func row(_ a: KeyAction) -> Widget {
        let b = Button().align(vertical: GTK_ALIGN_CENTER).size(width: 130)
        var waiting = false
        func label() {
            let k = s.keyMap.filter { $0.value == a }.keys.sorted().map(KeyAction.keyName)
            b.label = waiting ? "Press a key…" : k.isEmpty ? "—" : k.joined(separator: ", ")
        }
        b.track { label() }
        b.onClicked { waiting = true; b.grabFocus(); label() }
        let keys = KeyController()
        keys.phase(GTK_PHASE_CAPTURE)
        keys.onPressed { _, code, _ in
            guard waiting, let k = PCKeys.macCode(code) else { return false }
            waiting = false
            var m = s.keyMap.filter { $0.value != a }
            if k != 51 { m[k] = a }
            if k != 53 { s.keyMap = m }
            label()
            return true
        }
        b.add(keys)
        let focus = FocusController()
        focus.onLeave { waiting = false; label() }
        b.add(focus)
        return ActionRow(a.name).suffix(b)
    }
}
