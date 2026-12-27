import PocketKit
import SwiftUI

/// Video memory as it is now: the planes whole, their tiles, the
/// sprites and the colours.
struct VideoView: View {
    enum Tab: String, CaseIterable, Identifiable { case maps = "Planes", tiles = "Tiles", sprites = "Sprites", colours = "Colours"; var id: Self { self } }
    struct Drawn: Sendable { var image: CGImage?, width = 0, height = 0 }
    struct Sprite: Identifiable, Sendable { var id: Int, x: Int, y: Int, tile: Int, palette: Int, priority: Int, notes: String, visible: Bool }
    struct Plane: Sendable { var name: String, address: Int, scroll: [Int], front: Bool }
    struct Info: Sendable { var planes: [Plane] = [], sprites: [Sprite] = [], colours: [Int] = [], raw: [Int] = [], greys = false }
    @State private var machine = Machine.shared
    @State private var tab: Tab
    @State private var drawn = Drawn()
    @State private var info = Info()
    @State private var plane = 1
    @State private var layer = "plane1"
    @State private var palette = 0
    @State private var zoom = 3.0
    @State private var frame = true
    @State private var selected: Int?
    @State private var chosen = 0
    @State private var at: CGPoint?
    /// The console it last showed.
    @MainActor private(set) static weak var answered: EmulatorHost?
    init(tab: Tab = .maps) { _tab = State(initialValue: tab) }

    private var what: (String, [String: any Sendable]) {
        switch tab {
        case .maps: ("map", ["plane": plane])
        case .tiles: ("tiles", ["layer": layer, "palette": palette, "columns": 16])
        case .sprites: ("sprites", [:])
        case .colours: ("palette", [:])
        }
    }

    var body: some View {
        HSplitView {
            Group { if tab == .colours { colours } else { picture } }
                .frame(minWidth: 460, maxWidth: .infinity, minHeight: 420, maxHeight: .infinity).background(Color(white: 0.12))
            side.frame(minWidth: 290, idealWidth: 310, maxWidth: 380)
        }
        .navigationTitle("Video Memory")
        .navigationSubtitle(subtitle)
        .toolbar {
            ToolbarItem(placement: .principal) { Picker("Show", selection: $tab) { ForEach(Tab.allCases) { Text($0.rawValue).tag($0) } }.pickerStyle(.segmented) }
            ToolbarItem { Picker("Zoom", selection: $zoom) { ForEach([1, 2, 3, 4, 6, 8], id: \.self) { Text("\($0.formatted())×").tag($0) } } }
            ToolbarItem { Button { copy() } label: { Label("Copy", systemImage: "doc.on.doc") }.help("Copy the picture") }
        }
        .onChange(of: machine.consoles) { (drawn, info, selected, chosen, palette) = (Drawn(), Info(), nil, 0, 0) }
        .task(id: "\(machine.consoles) \(tab) \(plane) \(layer) \(palette)") {
            while !Task.isCancelled {
                let (w, a) = what
                let h = machine.host
                if let r = try? await h?.answer({ s in (Self.draw(s, w, a), Self.look(s)) }) {
                    if Task.isCancelled { return }
                    Self.answered = h
                    (drawn, info) = r
                }
                try? await Task.sleep(for: .milliseconds(machine.paused ? 300 : 100))
            }
        }
        .overlay { if !machine.isOn { ContentUnavailableView("The console’s off", systemImage: "power") } }
    }

    nonisolated private static func draw(_ s: Pocket, _ what: String, _ a: [String: any Sendable]) -> Drawn {
        guard let p = s.picture(of: what, a) else { return Drawn() }
        return Drawn(image: CGImage.pixels(p.pixels, width: p.width, height: p.height, alpha: true), width: p.width, height: p.height)
    }
    nonisolated private static func look(_ s: Pocket) -> Info {
        let h = s.object("hardware")
        var i = Info(greys: (h["picture"] as? JSON)?["greyGame"] as? Bool ?? false)
        i.planes = (h["planes"] as? [JSON] ?? []).map { Plane(name: $0["name"] as? String ?? "", address: $0["address"] as? Int ?? 0, scroll: $0["scroll"] as? [Int] ?? [0, 0], front: $0["front"] as? Bool ?? false) }
        i.sprites = s.list("sprites").map { d in
            let n = { (k: String) in d[k] as? Int ?? 0 }, yes = { (k: String) in d[k] as? Bool == true }
            let f = (yes("flipX") ? "↔" : "") + (yes("flipY") ? "↕" : "") + (yes("chained") ? "⛓" : "")
            return Sprite(id: n("number"), x: n("x"), y: n("y"), tile: n("tile"), palette: n("palette"), priority: n("priority"), notes: f, visible: yes("visible"))
        }
        i.colours = (s.picture(of: "palette")?.pixels ?? []).map { Int($0 & 0xFF) << 16 | Int($0 & 0xFF00) | Int($0 >> 16 & 0xFF) }
        // (A grey game has shades, a byte each; the others have colours, in words.)
        let (at, size) = i.greys ? (0x100, 1) : (0x200, 2)
        let hex = Array((s.object("peek", ["space": "video", "address": at, "length": (i.greys ? 24 : 192) * size])["hex"] as? String ?? "").filter(\.isHexDigit))
        let bytes = stride(from: 0, to: hex.count - 1, by: 2).map { Int(String(hex[$0..<$0 + 2]), radix: 16) ?? 0 }
        i.raw = i.greys ? bytes : stride(from: 0, to: bytes.count - 1, by: 2).map { bytes[$0] | bytes[$0 + 1] << 8 }
        return i
    }

    private var subtitle: String {
        guard machine.isOn else { return "" }
        guard let p = at, tab != .colours else { return info.planes.isEmpty ? "" : "160 × 152" }
        let (x, y) = (Int(p.x), Int(p.y))
        switch tab {
        case .tiles:
            let t = y / 8 * 16 + x / 8
            return t < 512 ? String(format: "Tile $%03X, at $%04X", t, 0xA000 + t * 16) : ""
        case .sprites: return "Sprite \(y / 8 * 16 + x / 8)"
        default: return "\(x), \(y)"
        }
    }

    private var picture: some View {
        ScrollView([.horizontal, .vertical]) {
            ZStack(alignment: .topLeading) {
                if let i = drawn.image { Image(decorative: i, scale: 1).resizable().interpolation(.none).frame(width: Double(drawn.width) * zoom, height: Double(drawn.height) * zoom) }
                if tab == .maps, frame { screen }
                if tab == .sprites, let n = selected {
                    let (w, h) = (8 * zoom, 8 * zoom)
                    Rectangle().strokeBorder(.tint, lineWidth: 2).frame(width: w, height: h).offset(x: Double(n % 16) * w, y: Double(n / 16) * h)
                }
            }
            .background(Color(white: 0.2))
            .contentShape(Rectangle())
            .onContinuousHover { if case .active(let p) = $0 { at = CGPoint(x: p.x / zoom, y: p.y / zoom) } else { at = nil } }
            .onTapGesture { p in
                if tab == .sprites, drawn.width > 0 { selected = min(63, Int(p.y / zoom) / 8 * 16 + Int(p.x / zoom) / 8) }
            }
            .clipped()
            .padding(16)
        }
    }

    /// What of the plane's on the screen: it goes round.
    private var screen: some View {
        let s = info.planes.indices.contains(plane - 1) ? info.planes[plane - 1].scroll : [0, 0]
        return ForEach(0..<4) { i in
            Rectangle().strokeBorder(.yellow, lineWidth: 1.5).frame(width: 160 * zoom, height: 152 * zoom).offset(x: Double(s[0] - i % 2 * 256) * zoom, y: Double(s[1] - i / 2 * 256) * zoom)
        }.allowsHitTesting(false)
    }

    private var colours: some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 3), count: info.greys ? 8 : 16), spacing: 3) {
            ForEach(Array(info.colours.enumerated()), id: \.offset) { n, c in
                RoundedRectangle(cornerRadius: 3).fill(colour(c)).aspectRatio(1.4, contentMode: .fit)
                    .overlay { if n == chosen { RoundedRectangle(cornerRadius: 3).strokeBorder(.white, lineWidth: 2.5) } }
                    .onTapGesture { chosen = n }.accessibilityLabel("Colour \(n)")
            }
        }.padding(20)
    }

    @ViewBuilder private var side: some View {
        switch tab {
        case .maps:
            Form {
                Section {
                    Picker("Plane", selection: $plane) { ForEach(1..<3) { Text("Plane \($0)").tag($0) } }.pickerStyle(.segmented).labelsHidden()
                    if info.planes.indices.contains(plane - 1) {
                        let b = info.planes[plane - 1]
                        LabeledContent("Kept at", value: String(format: "$%04X", b.address))
                        LabeledContent("Scrolled", value: "\(b.scroll[0]), \(b.scroll[1])")
                        LabeledContent("Of the two", value: b.front ? "it’s in front" : "it’s behind")
                    }
                    Toggle("Show what’s on the screen", isOn: $frame)
                }
                Section { LayerSwitches() } footer: { Text("The yellow frame’s where the top line is. Each line can be scrolled by itself, and a program can move it all on the way down.").foregroundStyle(.secondary) }
            }.formStyle(.grouped)
        case .tiles:
            Form {
                Section {
                    Picker("As", selection: $layer) { Text("Sprites").tag("sprites"); Text("Plane 1").tag("plane1"); Text("Plane 2").tag("plane2") }.pickerStyle(.segmented)
                    Picker("Palette", selection: $palette) { ForEach(0..<(info.greys ? 2 : 16), id: \.self) { Text("\($0)").tag($0) } }
                }
                Section { Text("There are 512 tiles, of three colours and clear, for the planes and the sprites to share. A tile says nothing of its colours: whatever shows it chooses a palette, and each layer has its own.").foregroundStyle(.secondary) }
            }.formStyle(.grouped)
        case .sprites:
            Table(info.sprites, selection: $selected) {
                TableColumn("") { s in Text("\(s.id)").foregroundStyle(s.visible ? .primary : .tertiary) }.width(26)
                TableColumn("Where") { s in Text("\(s.x), \(s.y)").foregroundStyle(s.visible ? .primary : .tertiary) }.width(80)
                TableColumn("Tile") { s in Text(String(format: "$%03X", s.tile)).monospaced() }.width(42)
                TableColumn("Pal") { s in Text("\(s.palette)") }.width(24)
                TableColumn("Place") { s in Text(["hidden", "behind", "between", "in front"][s.priority & 3]) }.width(56)
                TableColumn("") { s in Text(s.notes) }.width(36)
            }.monospacedDigit()
        case .colours:
            Form {
                Section("Colour \(chosen)") {
                    let c = info.colours.indices.contains(chosen) ? info.colours[chosen] : 0, k = info.raw.indices.contains(chosen) ? info.raw[chosen] : 0
                    RoundedRectangle(cornerRadius: 8).fill(colour(c)).frame(height: 70)
                    if info.greys { LabeledContent("Shade", value: "\(k & 7), of 0 to 7") } else {
                        LabeledContent("Red, green, blue", value: "\(k & 15), \(k >> 4 & 15), \(k >> 8 & 15)")
                        LabeledContent("As it’s kept", value: String(format: "$%04X at $%04X", k, 0x8200 + chosen * 2))
                        ColorPicker("Change it", selection: Binding(get: { colour(c) }, set: { change($0) }), supportsOpacity: false)
                    }
                }
                Section {
                    let each = info.greys ? 8 : 64
                    Text("\(["Sprites", "Plane 1", "Plane 2"][min(2, chosen / each)]), palette \(chosen % each / 4), colour \(chosen % 4)." + (chosen % 4 == 0 ? " A tile’s colour 0 is clear, so this one’s never seen." : "")).foregroundStyle(.secondary)
                }
            }.formStyle(.grouped)
        }
    }

    private func change(_ c: Color) {
        guard let n = NSColor(c).usingColorSpace(.sRGB) else { return }
        let v = [n.redComponent, n.greenComponent, n.blueComponent].enumerated().reduce(0) { $0 | Int(($1.element * 15).rounded()) << ($1.offset * 4) }
        machine.debugger.run("poke", ["space": "video", "address": 0x200 + chosen * 2, "value": v, "size": 2])
    }
    private func copy() {
        guard let i = drawn.image else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.writeObjects([NSImage(cgImage: i, size: .zero)])
    }
}

func colour(_ rgb: Int) -> Color { Color(red: Double(rgb >> 16 & 255) / 255, green: Double(rgb >> 8 & 255) / 255, blue: Double(rgb & 255) / 255) }
