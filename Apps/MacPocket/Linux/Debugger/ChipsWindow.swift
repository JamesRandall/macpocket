import PocketKit
import CGtk
import Foundation

/// Everything inside: the picture and what changes on its way down, the
/// sound, the timers, and what's being copied.
@MainActor
enum ChipsWindow {
    enum Tab: String, CaseIterable { case raster = "Raster", sound = "Sound", timing = "Timers & DMA", everything = "The Rest" }
    private static var m: Machine { .shared }
    private static var d: DebuggerModel { m.debugger }

    static func make() -> Window { make(.raster) }
    static func make(_ tab: Tab) -> Window {
        let tabs = Tabs([(Tab.raster.rawValue, RasterView().widget), (Tab.sound.rawValue, sound()), (Tab.timing.rawValue, timing()), (Tab.everything.rawValue, everything())], selected: Tab.allCases.firstIndex(of: tab)!)
        let title = WindowTitle("Hardware")
        let w = toolWindow("Hardware", 1040, 700, header: HeaderBar(title: title).start(tabs.group), tabs.stack)
        w.minimumSize(width: 820, height: 480)
        w.track { title.subtitle = m.isOn ? m.paused ? "Paused" : "Running" : "The console’s off"; tabs.stack.isEnabled = m.isOn }
        d.watchers += 1
        d.wantsHardware += 1
        d.refresh()
        w.onDestroy { d.watchers -= 1; d.wantsHardware -= 1 }
        return w
    }

    /// The hardware, whenever there's more of it.
    private static func follow(_ w: Widget, _ show: @escaping @MainActor (JSON) -> Void) { w.track { _ = d.hardwareNumber; show(d.hardware) } }
    private static func page(_ w: Widget) -> Widget { ScrolledWindow(w.margin(20)) }

    /// The debugger's, at its side.
    static func little() -> Widget {
        let a = FactsView(), b = FactsView()
        let box = Box(.vertical, spacing: 16) {
            Button("All the Hardware…").action("app.hardware").align(horizontal: GTK_ALIGN_START)
            a.box
            Box(.vertical, spacing: 5) { Label("Sound", style: "heading").xalign(0); voices(compact: true) }
            b.box
        }
        follow(box) { a.show(picture($0)); b.show(other($0)) }
        box.onMap { d.wantsHardware += 1; d.refresh() }
        box.onUnmap { d.wantsHardware -= 1 }
        return ScrolledWindow(box.margin(14), horizontal: GTK_POLICY_NEVER)
    }
    private static func everything() -> Widget {
        let all = [FactsView(), FactsView()], b = Box(.horizontal, spacing: 40) { all.map { $0.box.align(vertical: GTK_ALIGN_START) } }.homogeneous()
        follow(b) { all[0].show(picture($0)); all[1].show(planes($0) + other($0)) }
        return page(b)
    }

    // MARK: Facts

    static func part(_ h: JSON, _ k: String) -> JSON { h[k] as? JSON ?? [:] }
    static func names(_ v: Any?) -> String { let l = v as? [String] ?? []; return l.isEmpty ? "none" : l.joined(separator: ", ") }
    static func yes(_ v: Any?) -> Bool { v as? Bool ?? false }

    static func picture(_ h: JSON) -> [Facts?] {
        let p = part(h, "picture"), w = p["window"] as? [Int] ?? [0, 0, 0, 0], o = p["offset"] as? [Int] ?? [0, 0]
        return [Facts("The Picture", [
            ("Drawn as", !yes(p["colour"]) ? "the grey console" : yes(p["greyGame"]) ? "a grey game, in colour" : "full colour"),
            ("Line, dot", "\(p["line"] ?? 0) of \(p["lines"] ?? 0), \(p["dot"] ?? 0)"),
            ("Frame", "\(p["frame"] ?? 0)\(yes(p["vblank"]) ? ", between pictures" : "")"),
            ("Window", "\(w[2]) × \(w[3]) at \(w[0]), \(w[1])"),
            ("Outside it", swatch(p["outside"])),
            ("Behind it all", swatch(p["background"]) + (yes(p["backgroundOn"]) ? "" : " off")),
            ("Sprites moved by", "\(o[0]), \(o[1])"),
            yes(p["inverted"]) ? ("Inverted", "yes") : nil,
            ("Drawing kept up", yes(p["overrun"]) ? "no: something wasn’t ready" : "yes"),
            ("Interrupt each picture", yes(p["vblankInterrupt"]) ? "on" : "off"),
            ("Lines tell timer 0", yes(p["linePulses"]) ? "yes" : "no")])]
    }
    private static func swatch(_ v: Any?) -> String { let c = Int(u32(v)); return String(format: "#%02X%02X%02X", c & 0xFF, c >> 8 & 0xFF, c >> 16 & 0xFF) }
    static func planes(_ h: JSON) -> [Facts?] {
        (h["planes"] as? [JSON] ?? []).map { b in
            let s = b["scroll"] as? [Int] ?? [0, 0]
            return Facts(b["name"] as? String ?? "", [("Map", String(format: "$%04X", b["address"] as? Int ?? 0)), ("Scrolled", "\(s[0]), \(s[1])"), ("In front", yes(b["front"]) ? "yes" : "no")])
        }
    }
    static func other(_ h: JSON) -> [Facts?] {
        let z = part(h, "z80"), c = part(h, "clock"), f = part(h, "flash"), saved = f["saved"] as? Int ?? 0
        return [Facts("The Main Processor", [("Running at", "\(((c["hz"] as? Double ?? 0) / 1e6).formatted(.number.precision(.fractionLength(3)))) MHz"),
                                             ("Watchdog", (h["watchdog"] as? Double).map { "\(max(0, $0).formatted(.number.precision(.fractionLength(2)))) s left" } ?? "off")]),
                Facts("The Z80", [("Now", !yes(z["running"]) ? "held in reset" : yes(z["halted"]) ? "waiting for an interrupt" : "running"), ("Last word between them", String(format: "$%02X", z["mail"] as? Int ?? 0))]),
                Facts("The Clock", [("Says", c["time"] as? String ?? ""), ("Alarm", yes(c["alarmOn"]) ? "day \(c["alarm"] as? String ?? "")" : "off")]),
                Facts("The Cartridge’s Flash", (f["chips"] as? [JSON] ?? []).enumerated().map { n, c in ("Chip \(n + 1), \((c["size"] as? Int ?? 0) >> 17) megabits", c["doing"] as? String ?? "") }
                      + [("Written over", saved == 0 ? "none of it" : CartridgeWindow.size(saved))]),
                Facts("Buttons", [("Held", names(h["buttons"]))])]
    }

    // MARK: Switches

    static let layerNames = ["Plane 1", "Plane 2", "Sprites", "Window"]
    /// Planes and sprites, to take away and put back.
    static func layers() -> Widget {
        Box(.vertical, spacing: 5) {
            Label("Layers", style: "heading").xalign(0)
            Box(.horizontal, spacing: 5) {
                for (i, n) in layerNames.enumerated() {
                    let l = Label(n, style: "caption-heading"), b = Button(child: l) { m.hide(layers: m.hiddenLayers ^ 1 << i) }
                    b.track { let off = m.hiddenLayers >> i & 1 == 1; l.setStyle("off", off); b.tooltip(off ? "Draw \(n) again" : "Don’t draw \(n)") }
                }
            }
        }
    }

    private static let short = ["1", "2", "3", "N", "DL", "DR"]
    /// The six voices, to look at and to silence.
    static func voices(compact: Bool) -> Widget {
        let row = Box(.horizontal, spacing: compact ? 4 : 18).homogeneous()
        var bars: [(area: DrawingArea, label: Label, button: Button)] = [], levels: [([Double], Bool)] = [], names: [String] = []
        follow(row) { h in
            let l = part(h, "sound")["voices"] as? [JSON] ?? [], new = l.map { $0["name"] as? String ?? "" }
            // (A sample's as it goes by: silence is in the middle.)
            levels = l.map { v in (v["kind"] as? String == "dac" ? [Double(abs((v["level"] as? Int ?? 128) - 128)) / 128] : ["left", "right"].map { Double(v[$0] as? Int ?? 0) / 15 }, yes(v["muted"])) }
            if new != names {
                names = new
                row.removeAll()
                bars = new.enumerated().map { n, name in
                    let area = DrawingArea(width: 36, height: compact ? 40 : 120) { c, w, h in
                        guard levels.indices.contains(n) else { return }
                        let (all, muted) = levels[n], each = (w - Double(all.count - 1) * 2) / Double(max(1, all.count))
                        for (i, level) in all.enumerated() {
                            let x = Double(i) * (each + 2), up = h * min(1, max(0, level))
                            c.color(0.5, 0.5, 0.5, 0.2); c.roundedRectangle(x, 0, each, h, radius: 4); c.fill()
                            if up > 0 { if muted { c.color(0.5, 0.5, 0.5) } else { c.paint(all.count == 1 ? Look.copper : n == 3 ? Look.mist : Look.slate) }; c.roundedRectangle(x, h - up, each, up, radius: min(4, up / 2)); c.fill() }
                        }
                    }
                    let label = Label(compact && short.indices.contains(n) ? short[n] : name, style: "caption-heading")
                    let b = Button(child: Box(.vertical, spacing: 3) { area; label }) { m.mute(voices: levels.enumerated().reduce(0) { $0 | ($1.element.1 ? 1 << $1.offset : 0) } ^ 1 << n) }.style("flat", "bar").tooltip(name)
                    row.append(b)
                    return (area, label, b)
                }
            }
            for (n, b) in bars.enumerated() { b.area.queueDraw(); b.label.setStyle("off", levels[n].1); b.button.accessibleLabel(names[n] + (levels[n].1 ? ", silenced" : "")) }
        }
        return Box(.vertical, spacing: 6) { Label(compact ? "Click a voice to silence it." : "Three tones and a noise, each with its own loudness left and right, and two outputs for samples. Click one to silence it.", style: "caption", "dim-label").xalign(0).wrap(); row }
    }

    // MARK: Sound, and timing

    private static func sound() -> Widget {
        let table = WordTable(), all = FactsView()
        let b = Box(.vertical, spacing: 18) {
            voices(compact: false)
            table.grid
            all.box.size(width: 300).align(horizontal: GTK_ALIGN_START)
        }
        follow(b) { h in
            let s = part(h, "sound"), n = { (v: JSON, k: String) in v[k] as? Int ?? 0 }
            table.show([["Voice", "Pitch", "Period", "Left", "Right", "With"]] + (s["voices"] as? [JSON] ?? []).enumerated().map { i, v in
                let dac = v["kind"] as? String == "dac"
                return [v["name"] as? String ?? "", dac ? "" : "\(Int(v["hz"] as? Double ?? 0)) Hz", dac ? "" : "\(n(v, "period"))",
                        !dac ? "\(n(v, "left"))" : i == 4 ? "\(n(v, "level") - 128)" : "", !dac ? "\(n(v, "right"))" : i == 5 ? "\(n(v, "level") - 128)" : "",
                        i != 3 ? "" : yes(v["white"]) ? "white noise" : "a buzz"]
            })
            all.show([Facts("All Together", [("The sound chip", yes(s["on"]) ? "on" : "switched off")])])
        }
        return page(b)
    }

    /// The timers, the copying that interrupts set off, and the interrupts.
    private static func timing() -> Widget {
        let timers = WordTable(), dma = WordTable(), interrupts = WordTable()
        func group(_ n: String, _ about: String? = nil, _ t: WordTable) -> Widget {
            Box(.vertical, spacing: 6) { Label(n, style: "heading").xalign(0); if let about { Label(about, style: "caption", "dim-label").xalign(0).wrap() }; t.grid }.align(vertical: GTK_ALIGN_START)
        }
        let b = Box(.horizontal, spacing: 44) {
            Box(.vertical, spacing: 20) { group("Timers", nil, timers); group("Micro DMA", "Each copies one thing every time its interrupt comes, with no program run.", dma) }
            group("Interrupts", nil, interrupts)
        }
        follow(b) { h in
            let off = { (k: String, on: (JSON) -> Bool) in Set((h[k] as? [JSON] ?? []).enumerated().filter { !on($0.element) }.map { $0.offset + 1 }) }
            timers.show([["", "Count", "Up to", "Counts", "As"]] + (h["timers"] as? [JSON] ?? []).map { t in
                ["\(t["timer"] ?? 0)", yes(t["on"]) ? "\(t["count"] ?? 0)" : "off", "\(t["limit"] ?? 0)", t["clock"] as? String ?? "", t["mode"] as? String ?? ""]
            }, faint: off("timers") { yes($0["on"]) })
            dma.show([["", "Started by", "Left", "From", "To", "Bytes", "Address"]] + (h["dma"] as? [JSON] ?? []).map { d in
                ["\(d["channel"] ?? 0)", d["start"] as? String ?? "nothing", "\(d["count"] ?? 0)", "$" + hexa(u32(d["from"])), "$" + hexa(u32(d["to"])), "\(d["size"] ?? 1)", d["mode"] as? String ?? ""]
            }, faint: off("dma") { $0["start"] is String })
            interrupts.show([["", "Level", ""]] + (h["interrupts"] as? [JSON] ?? []).map { i in
                let l = i["level"] as? Int ?? 0
                return [i["name"] as? String ?? "", l == 0 ? "off" : l == 7 ? "always" : "\(l)", yes(i["waiting"]) ? "waiting" : ""]
            }, faint: off("interrupts") { $0["level"] as? Int ?? 0 > 0 })
        }
        return page(b)
    }
}

/// What a write to the picture's chip changes.
private enum WriteKind: String, CaseIterable {
    case colour = "Colours", scroll = "Scrolling", window = "Window", plane = "Planes", sprite = "Sprites", tile = "Tiles", other = "The rest"
    init(_ a: Int) {
        self = switch a {
        case 0x8100..<0x8120, 0x8200..<0x8400: .colour
        case 0x8020, 0x8021, 0x8032...0x8035: .scroll
        case 0x8002...0x8005: .window
        case 0x8030, 0x9000..<0xA000: .plane
        case 0x8800..<0x8C40: .sprite
        case 0xA000..<0xC000: .tile
        default: .other
        }
    }
    var paint: Paint {
        switch self {
        case .colour: Paint(1, 0.85, 0.1)
        case .scroll: Ink.cyan
        case .window: Ink.pink
        case .plane: Paint(0.3, 0.85, 0.4)
        case .sprite: Paint(0.72, 0.4, 0.95)
        case .tile: Paint(1, 0.6, 0.1)
        case .other: Paint(1, 1, 1)
        }
    }
}

/// The last frame, with a dot wherever a register was written.
@MainActor
private final class RasterView {
    struct Write: Equatable, Sendable { var line: Int, dot: Int, address: Int, name: String, value: Int, dma: Bool }
    struct Shot: Sendable { var image: CGImage?, width: Int, height: Int, writes: [Write], total: Int }
    private var size = (width: 160, height: 152), writes: [Write] = [], selected: Int?, strength = 1.0
    private let picture = DotView(), table = Table(), total = Label("", style: "caption", "dim-label").xalign(0).wrap()
    private(set) var widget: Widget!

    init() {
        picture.area.expand()
        picture.over = { [unowned self] c, x, y in
            for (i, w) in writes.enumerated() where w.line < size.height {
                // (Those at the right-hand side are between the lines.)
                c.paint(WriteKind(w.address).paint, strength)
                c.circle(min(Double(w.dot), Double(size.width)) * x, (Double(w.line) + 0.5) * y, radius: i == selected ? 6 : 2.5)
                c.fill()
            }
        }
        let key = WrapBox(spacing: 12)
        for k in WriteKind.allCases {
            key.append(Box(.horizontal, spacing: 5) { DrawingArea(width: 9, height: 9) { c, _, _ in c.color(0, 0, 0, 0.4); c.circle(4.5, 4.5, radius: 4.5); c.fill(); c.paint(k.paint); c.circle(4.5, 4.5, radius: 3.7); c.fill() }.align(vertical: GTK_ALIGN_CENTER); Label(k.rawValue, style: "caption") })
        }
        let dots = Scale(value: 1, range: 0...1, step: 0.05) { [unowned self] in strength = $0; picture.area.queueDraw() }.drawValue(false).size(width: 130).tooltip("Dots")
        table.column("Line, dot", width: 90) { [unowned self] in "\(writes[$0].line), \(writes[$0].dot)" }
        table.column("What", expand: true) { [unowned self] in writes[$0].name }
        table.column("Value", width: 60, monospace: true) { [unowned self] in String(format: "$%02X", writes[$0].value) }
        table.column("By", width: 50) { [unowned self] in writes[$0].dma ? "DMA" : "" }
        table.onSelectionChanged { [unowned self] in selected = $0.first; picture.area.queueDraw() }
        let left = Box(.vertical) { picture.area.style("screen"); Box(.horizontal, spacing: 12) { key.expand(horizontal: true); dots }.margin(10) }
        let right = Box(.vertical) { Box(.vertical, spacing: 10) { ChipsWindow.layers(); total }.margin(12); ScrolledWindow(table).expand() }.size(width: 370)
        widget = Paned(.horizontal, start: left, end: right, position: 640).resizes(start: true, end: false).keep(self)
        poll(widget, { 200 }, { { s in
            let l = s.object("picture_log", ["max": 3000]), p = s.picture()
            let w = (l["changes"] as? [JSON] ?? []).map { w in Write(line: w["line"] as? Int ?? 0, dot: w["dot"] as? Int ?? 0, address: w["address"] as? Int ?? 0, name: w["name"] as? String ?? "", value: w["value"] as? Int ?? 0, dma: w["dma"] as? Bool ?? false) }
            return Shot(image: p.image, width: p.width, height: p.height, writes: w, total: l["total"] as? Int ?? w.count)
        } }) { [unowned self] (s: Shot) in
            total.text = "\(s.total) writes to the picture’s chip last frame"
            size = (s.width, s.height)
            if s.writes != writes { writes = s.writes; table.reload(count: writes.count) }
            picture.show(s.image)
        }
        widget.onUnmap { Machine.shared.host?.send { _ = try? $0.command("options", ["logPicture": false]) } }
    }
}
