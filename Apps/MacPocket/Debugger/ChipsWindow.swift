import PocketKit
import SwiftUI

/// Everything inside: the picture and what changes on its way down, the
/// sound, the timers, and what's being copied.
struct ChipsWindow: View {
    enum Tab: String, CaseIterable, Identifiable { case raster = "Raster", sound = "Sound", timing = "Timers & DMA", everything = "The Rest"; var id: Self { self } }
    @State private var machine = Machine.shared
    @State private var tab: Tab
    init(tab: Tab = .raster) { _tab = State(initialValue: tab) }
    private var d: DebuggerModel { machine.debugger }

    var body: some View {
        let _ = d.hardwareNumber
        Group {
            switch tab {
            case .raster: RasterView(h: d.hardware)
            case .sound: SoundView(h: d.hardware)
            case .timing: TimingView(h: d.hardware)
            case .everything:
                ScrollView { HStack(alignment: .top, spacing: 40) { PictureRows(h: d.hardware); VStack(alignment: .leading, spacing: 16) { PlaneRows(h: d.hardware); OtherRows(h: d.hardware) } }.padding(20) }
            }
        }
        .frame(minWidth: 760, maxWidth: .infinity, minHeight: 480, maxHeight: .infinity)
        .navigationTitle("Hardware")
        .navigationSubtitle(machine.isOn ? machine.paused ? "Paused" : "Running" : "The console’s off")
        .toolbar { ToolbarItem(placement: .principal) { Picker("Show", selection: $tab) { ForEach(Tab.allCases) { Text($0.rawValue).tag($0) } }.pickerStyle(.segmented) } }
        .onAppear { d.watchers += 1; d.wantsHardware += 1; d.refresh() }
        .onDisappear { d.watchers -= 1; d.wantsHardware -= 1 }
        .disabled(!machine.isOn)
    }
}

/// Asks for something again and again, while it's looked at.
struct Polling<T: Sendable>: ViewModifier {
    let every: Duration
    let ask: @Sendable (Pocket) throws -> T
    let take: (T) -> Void
    func body(content: Content) -> some View {
        content.task(id: Machine.shared.consoles) {
            while !Task.isCancelled {
                if let v = try? await Machine.shared.host?.answer(ask), !Task.isCancelled { take(v) }
                try? await Task.sleep(for: every)
            }
        }
    }
}
extension View {
    func polling<T: Sendable>(_ every: Duration, _ ask: @escaping @Sendable (Pocket) throws -> T, _ take: @escaping (T) -> Void) -> some View { modifier(Polling(every: every, ask: ask, take: take)) }
}

private func part(_ h: JSON, _ k: String) -> JSON { h[k] as? JSON ?? [:] }
private func names(_ v: Any?) -> String { let l = v as? [String] ?? []; return l.isEmpty ? "none" : l.joined(separator: ", ") }
private func yes(_ v: Any?) -> Bool { v as? Bool ?? false }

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
    var colour: Color { switch self { case .colour: .yellow; case .scroll: .cyan; case .window: .pink; case .plane: .green; case .sprite: .purple; case .tile: .orange; case .other: .white } }
}

/// The last frame, with a dot wherever a register was written.
private struct RasterView: View {
    let h: JSON
    struct Write: Identifiable, Sendable { var id: Int, line: Int, dot: Int, address: Int, name: String, value: Int, dma: Bool }
    struct Shot: Sendable { var image: CGImage?, width: Int, height: Int, writes: [Write], total: Int }
    @State private var shot: Shot?
    @State private var dots = 1.0
    @State private var selection: Int?
    var body: some View {
        HSplitView {
            VStack(spacing: 0) {
                GeometryReader { g in
                    ZStack(alignment: .topLeading) {
                        if let s = shot, let i = s.image {
                            Image(decorative: i, scale: 1).resizable().interpolation(.none)
                            Canvas { c, size in
                                let (x, y) = (size.width / Double(max(1, s.width)), size.height / Double(max(1, s.height)))
                                for w in s.writes where w.line < s.height {
                                    // (Those at the right-hand side are between the lines.)
                                    let r = w.id == selection ? 6.0 : 2.5, px = Double(w.dot) * x - r
                                    c.fill(Path(ellipseIn: CGRect(x: px, y: (Double(w.line) + 0.5) * y - r, width: r * 2, height: r * 2)), with: .color(WriteKind(w.address).colour))
                                }
                            }.opacity(dots)
                        }
                    }.frame(width: g.size.width, height: g.size.height)
                }.aspectRatio(160 / 152, contentMode: .fit).frame(maxWidth: .infinity, maxHeight: .infinity).background(.black)
                HStack {
                    ForEach(WriteKind.allCases, id: \.self) { k in Label { Text(k.rawValue) } icon: { Circle().fill(k.colour).frame(width: 9, height: 9) }.font(.caption) }
                    Spacer()
                    Slider(value: $dots, in: 0...1) { Text("Dots") }.frame(width: 150)
                }.padding(10)
            }.frame(minWidth: 460, maxWidth: .infinity)
            VStack(alignment: .leading, spacing: 0) {
                VStack(alignment: .leading, spacing: 10) {
                    LayerSwitches()
                    Text("\(shot?.total ?? 0) writes to the picture’s chip last frame").font(.caption).foregroundStyle(.secondary)
                }.padding(12)
                Table(shot?.writes ?? [], selection: $selection) {
                    TableColumn("Line, dot") { w in Text("\(w.line), \(w.dot)").monospacedDigit() }.width(70)
                    TableColumn("What") { w in Text(w.name).help(String(format: "$%04X", w.address)) }.width(150)
                    TableColumn("Value") { w in Text(String(format: "$%02X", w.value)).monospaced() }.width(48)
                    TableColumn("By") { w in Text(w.dma ? "DMA" : "").foregroundStyle(.secondary) }.width(48)
                }
            }.frame(minWidth: 280, idealWidth: 310, maxWidth: 380)
        }
        .polling(.milliseconds(200), { s in
            let l = s.object("picture_log", ["max": 3000]), p = s.picture()
            let w = (l["changes"] as? [JSON] ?? []).enumerated().map { i, w in
                Write(id: i, line: w["line"] as? Int ?? 0, dot: w["dot"] as? Int ?? 0, address: w["address"] as? Int ?? 0, name: w["name"] as? String ?? "", value: w["value"] as? Int ?? 0, dma: w["dma"] as? Bool ?? false)
            }
            return Shot(image: p.image, width: p.width, height: p.height, writes: w, total: l["total"] as? Int ?? w.count)
        }, { shot = $0 })
        .onDisappear { Machine.shared.host?.send { _ = try? $0.command("options", ["logPicture": false]) } }
    }
}

/// Planes and sprites, to take away and put back.
struct LayerSwitches: View {
    @State private var machine = Machine.shared
    var body: some View {
        ChipGroup("Layers") {
            HStack(spacing: 5) {
                ForEach(Array(["Plane 1", "Plane 2", "Sprites", "Window"].enumerated()), id: \.offset) { i, n in
                    let off = machine.hiddenLayers >> i & 1 == 1
                    Button { machine.hide(layers: machine.hiddenLayers ^ 1 << i) } label: { Text(n).font(.caption.bold()).strikethrough(off).foregroundStyle(off ? .red : .primary).padding(.horizontal, 6).padding(.vertical, 4).background(.quaternary, in: RoundedRectangle(cornerRadius: 5)) }
                        .buttonStyle(.plain).help(off ? "Draw \(n) again" : "Don’t draw \(n)")
                }
            }
        }
    }
}

/// A colour as the chip keeps it: four bits each of blue, green and red.
func kept(_ v: Any?) -> String { String(format: "$%03X", v as? Int ?? 0) }

struct PictureRows: View {
    let h: JSON
    var body: some View {
        let p = part(h, "picture"), w = p["window"] as? [Int] ?? [0, 0, 0, 0], o = p["offset"] as? [Int] ?? [0, 0]
        ChipGroup("The Picture") {
            ChipRow("Drawn as", !yes(p["colour"]) ? "the grey console" : yes(p["greyGame"]) ? "a grey game, in colour" : "full colour")
            ChipRow("Line, dot", "\(p["line"] ?? 0) of \(p["lines"] ?? 0), \(p["dot"] ?? 0)")
            ChipRow("Frame", "\(p["frame"] ?? 0)\(yes(p["vblank"]) ? ", between pictures" : "")")
            ChipRow("Window", "\(w[2]) × \(w[3]) at \(w[0]), \(w[1])")
            ground("Outside it", p["outside"])
            ground("Behind it all", p["background"], yes(p["backgroundOn"]) ? "" : "off")
            ChipRow("Sprites moved by", "\(o[0]), \(o[1])")
            if yes(p["inverted"]) { ChipRow("Inverted", "yes") }
            ChipRow("Drawing kept up", yes(p["overrun"]) ? "no: something wasn’t ready" : "yes")
            ChipRow("Interrupt each picture", yes(p["vblankInterrupt"]) ? "on" : "off")
            ChipRow("Lines tell timer 0", yes(p["linePulses"]) ? "yes" : "no")
        }
    }
    private func ground(_ n: String, _ v: Any?, _ note: String = "") -> some View {
        let c = Int(u32(v))
        return HStack {
            Text(n).foregroundStyle(.secondary)
            Spacer()
            RoundedRectangle(cornerRadius: 3).fill(colour((c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF)).frame(width: 26, height: 13)
            if !note.isEmpty { Text(note) }
        }.font(.callout)
    }
}

private struct PlaneRows: View {
    let h: JSON
    var body: some View {
        ForEach(Array((h["planes"] as? [JSON] ?? []).enumerated()), id: \.offset) { _, b in
            let s = b["scroll"] as? [Int] ?? [0, 0]
            ChipGroup(b["name"] as? String ?? "") {
                ChipRow("Map", String(format: "$%04X", b["address"] as? Int ?? 0))
                ChipRow("Scrolled", "\(s[0]), \(s[1])")
                ChipRow("In front", yes(b["front"]) ? "yes" : "no")
            }
        }
    }
}

struct OtherRows: View {
    let h: JSON
    var body: some View {
        let z = part(h, "z80"), c = part(h, "clock"), f = part(h, "flash")
        ChipGroup("The Main Processor") {
            ChipRow("Running at", "\(((c["hz"] as? Double ?? 0) / 1e6).formatted(.number.precision(.fractionLength(3)))) MHz")
            ChipRow("Watchdog", (h["watchdog"] as? Double).map { "\(max(0, $0).formatted(.number.precision(.fractionLength(2)))) s left" } ?? "off")
        }
        ChipGroup("The Z80") {
            ChipRow("Now", !yes(z["running"]) ? "held in reset" : yes(z["halted"]) ? "waiting for an interrupt" : "running")
            ChipRow("Last word between them", String(format: "$%02X", z["mail"] as? Int ?? 0))
        }
        ChipGroup("The Clock") {
            ChipRow("Says", c["time"] as? String ?? "")
            ChipRow("Alarm", yes(c["alarmOn"]) ? "day \(c["alarm"] as? String ?? "")" : "off")
        }
        ChipGroup("The Cartridge’s Flash") {
            ForEach(Array((f["chips"] as? [JSON] ?? []).enumerated()), id: \.offset) { n, c in ChipRow("Chip \(n + 1), \((c["size"] as? Int ?? 0) >> 17) megabits", c["doing"] as? String ?? "") }
            ChipRow("Written over", (f["saved"] as? Int ?? 0) == 0 ? "none of it" : Int64(f["saved"] as? Int ?? 0).formatted(.byteCount(style: .memory)))
        }
        ChipGroup("Buttons") { ChipRow("Held", names(h["buttons"])) }
    }
}

/// The six voices, to look at and to silence.
struct VoicesView: View {
    let h: JSON
    var compact = false
    private static let short = ["1", "2", "3", "N", "DL", "DR"]
    var body: some View {
        let l = part(h, "sound")["voices"] as? [JSON] ?? []
        Text(compact ? "Click a voice to silence it." : "Three tones and a noise, each with its own loudness left and right, and two outputs for samples. Click one to silence it.").font(.caption).foregroundStyle(.secondary)
        HStack(spacing: compact ? 4 : 18) {
            ForEach(Array(l.enumerated()), id: \.offset) { n, v in
                let muted = yes(v["muted"]), dac = v["kind"] as? String == "dac", name = v["name"] as? String ?? ""
                // (A sample's as it goes by: silence is in the middle.)
                let levels = dac ? [Double(abs((v["level"] as? Int ?? 128) - 128)) / 128] : ["left", "right"].map { Double(v[$0] as? Int ?? 0) / 15 }
                Button { Machine.shared.mute(voices: l.enumerated().reduce(0) { $0 | (yes($1.element["muted"]) ? 1 << $1.offset : 0) } ^ 1 << n) } label: {
                    VStack(spacing: 3) {
                        HStack(spacing: 2) {
                            ForEach(Array(levels.enumerated()), id: \.offset) { _, level in
                                ZStack(alignment: .bottom) {
                                    RoundedRectangle(cornerRadius: 4).fill(.quaternary)
                                    RoundedRectangle(cornerRadius: 4).fill(muted ? Color.gray : dac ? Theme.copper : n == 3 ? Theme.mist : Theme.slate).frame(height: (compact ? 40 : 120) * min(1, max(0, level)))
                                }
                            }
                        }.frame(height: compact ? 40 : 120)
                        Text(compact ? Self.short[min(n, 5)] : name).font(.caption.bold()).lineLimit(1).minimumScaleFactor(0.7).strikethrough(muted).foregroundStyle(muted ? .red : .primary)
                    }.contentShape(Rectangle())
                }.buttonStyle(.plain).help(name).accessibilityLabel("\(name)\(muted ? ", silenced" : "")")
            }
        }
    }
}

private struct SoundView: View {
    let h: JSON
    var body: some View {
        let s = part(h, "sound"), all = s["voices"] as? [JSON] ?? []
        let n = { (v: JSON, k: String) in v[k] as? Int ?? 0 }
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                VoicesView(h: h)
                Grid(alignment: .leading, horizontalSpacing: 26, verticalSpacing: 5) {
                    GridRow { ForEach(["Voice", "Pitch", "Period", "Left", "Right", "With"], id: \.self) { Text($0).foregroundStyle(.secondary) } }
                    Divider()
                    ForEach(Array(all.enumerated()), id: \.offset) { i, v in
                        let dac = v["kind"] as? String == "dac"
                        GridRow {
                            Text(v["name"] as? String ?? "")
                            Text(dac ? "" : "\(Int(v["hz"] as? Double ?? 0)) Hz")
                            Text(dac ? "" : "\(n(v, "period"))")
                            Text(!dac ? "\(n(v, "left"))" : i == 4 ? "\(n(v, "level") - 128)" : "")
                            Text(!dac ? "\(n(v, "right"))" : i == 5 ? "\(n(v, "level") - 128)" : "")
                            Text(i != 3 ? "" : yes(v["white"]) ? "white noise" : "a buzz")
                        }.font(.callout).monospacedDigit()
                    }
                }.frame(maxWidth: 620, alignment: .leading)
                ChipRow("The sound chip", yes(s["on"]) ? "on" : "switched off").frame(maxWidth: 300)
            }.padding(20)
        }
    }
}

/// The timers, the copying that interrupts set off, and the interrupts.
private struct TimingView: View {
    let h: JSON
    var body: some View {
        let timers = h["timers"] as? [JSON] ?? [], dma = h["dma"] as? [JSON] ?? [], interrupts = h["interrupts"] as? [JSON] ?? []
        ScrollView {
            HStack(alignment: .top, spacing: 44) {
                VStack(alignment: .leading, spacing: 20) {
                    ChipGroup("Timers") {
                        table(["", "Count", "Up to", "Counts", "As"], timers.map { t in
                            let on = yes(t["on"])
                            return (on, ["\(t["timer"] ?? 0)", on ? "\(t["count"] ?? 0)" : "off", "\(t["limit"] ?? 0)", t["clock"] as? String ?? "", t["mode"] as? String ?? ""])
                        })
                    }
                    ChipGroup("Micro DMA") {
                        Text("Each copies one thing every time its interrupt comes, with no program run.").font(.caption).foregroundStyle(.secondary)
                        table(["", "Started by", "Left", "From", "To", "Bytes", "Address"], dma.map { d in
                            let by = d["start"] as? String
                            return (by != nil, ["\(d["channel"] ?? 0)", by ?? "nothing", "\(d["count"] ?? 0)", "$" + hexa(u32(d["from"])), "$" + hexa(u32(d["to"])), "\(d["size"] ?? 1)", d["mode"] as? String ?? ""])
                        })
                    }
                }
                ChipGroup("Interrupts") {
                    table(["", "Level", ""], interrupts.map { i in
                        let l = i["level"] as? Int ?? 0
                        return (l > 0, [i["name"] as? String ?? "", l == 0 ? "off" : l == 7 ? "always" : "\(l)", yes(i["waiting"]) ? "waiting" : ""])
                    })
                }
            }.frame(maxWidth: .infinity, alignment: .leading).padding(20)
        }
    }
    private func table(_ heads: [String], _ rows: [(Bool, [String])]) -> some View {
        Grid(alignment: .leading, horizontalSpacing: 16, verticalSpacing: 5) {
            GridRow { ForEach(Array(heads.enumerated()), id: \.offset) { Text($1).foregroundStyle(.secondary) } }
            ForEach(Array(rows.enumerated()), id: \.offset) { _, r in GridRow { ForEach(Array(r.1.enumerated()), id: \.offset) { Text($1).foregroundStyle(r.0 ? .primary : .tertiary) } } }
        }.font(.callout).monospacedDigit()
    }
}
