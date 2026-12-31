import PocketKit
import CGtk
import Foundation

/// Video memory as it is now: the planes whole, their tiles, the
/// sprites and the colours.
@MainActor
enum VideoWindow {
    enum Tab: String, CaseIterable { case maps = "Planes", tiles = "Tiles", sprites = "Sprites", colours = "Colours" }
    /// The console it last showed.
    fileprivate(set) static weak var answered: EmulatorHost?
    static func make() -> Window { make(.maps) }
    static func make(_ tab: Tab) -> Window { VideoView(tab).window }
}

@MainActor
private final class VideoView {
    struct Sprite: Equatable, Sendable { var id = 0, x = 0, y = 0, tile = 0, palette = 0, priority = 0, notes = "", visible = false }
    struct Plane: Sendable { var name: String, address: Int, scroll: [Int], front: Bool }
    struct Info: Sendable { var planes: [Plane] = [], sprites: [Sprite] = [], colours: [Int] = [], raw: [Int] = [], greys = false }
    /// What's being looked at: an answer about anything else is too late.
    struct Asked: Equatable, Sendable { var tab: VideoWindow.Tab, plane = 1, layer = "plane1", palette = 0 }
    private var m: Machine { .shared }
    private var tab: VideoWindow.Tab { didSet { changed() } }
    private var info = Info(), plane = 1, layer = "plane1", palette = 0, frame = true, chosen = 0
    private var selected: Int?, at: (x: Int, y: Int)?
    private let picture = DotView(), title = WindowTitle("Video Memory"), left = Stack(), right = Stack(), consoleOff = StatusPage(icon: "system-shutdown-symbolic", title: "The console’s off")
    private let facts = FactsView(), sprites = Table(), swatches: DrawingArea, one: DrawingArea, colourFacts = FactsView(), colourNote = Label("", style: "dim-label").xalign(0).wrap()
    private let palettes = SpinButton(value: 0, range: 0...15), picker = gtk_color_dialog_button_new(gtk_color_dialog_new())!
    private var settling = false
    private(set) var window: Window!

    init(_ t: VideoWindow.Tab) {
        tab = t
        weak var me: VideoView?
        swatches = DrawingArea { c, w, h in me?.drawColours(c, w, h) }
        one = DrawingArea(height: 70) { c, w, h in if let me { c.paint(Paint(me.colour)); c.roundedRectangle(0, 0, w, h, radius: 8); c.fill() } }
        me = self
        picture.zoom = 3
        picture.over = { [unowned self] c, dot, _ in over(c, dot) }
        left.add(ScrolledWindow(picture.area.align(horizontal: GTK_ALIGN_CENTER, vertical: GTK_ALIGN_CENTER).margin(16)), name: "picture").add(swatches.margin(20), name: "colours").expand()
        left.style("video-back")
        sides()
        let zooms = [1.0, 2, 3, 4, 6, 8], zoom = DropDown(zooms.map { "\($0.formatted())×" }, selected: 2) { [unowned self] in picture.zoom = zooms[$0] }.tooltip("Zoom")
        let group = ToggleGroup(VideoWindow.Tab.allCases.map(\.rawValue), selected: VideoWindow.Tab.allCases.firstIndex(of: t)!) { [unowned self] in tab = VideoWindow.Tab.allCases[$0] }
        let copy = Button(icon: "edit-copy-symbolic") { [unowned self] in if let i = picture.image?.png { Clipboard.setPNG(i) } }.tooltip("Copy the picture")
        let both = Paned(.horizontal, start: left, end: right.size(width: 340), position: 670).resizes(start: true, end: false)
        let bar = HeaderBar(title: title).start(group).end(copy).end(zoom)
        window = toolWindow("Video Memory", 1040, 700, header: bar, Overlay(both) { consoleOff }.expand())
        window.minimumSize(width: 820, height: 480)
        window.keep(self)

        let motion = MotionController()
        motion.onMotion { [unowned self] x, y in at = picture.dot(x, y); say() }
        motion.onLeave { [unowned self] in at = nil; say() }
        picture.area.add(motion)
        picture.area.onClick { [unowned self] _, x, y in
            guard tab == .sprites, let d = picture.dot(x, y) else { return }
            selected = min(63, d.y / 8 * 16 + d.x / 8)
            sprites.select([selected!])
            picture.area.queueDraw()
        }
        swatches.onClick { [unowned self] _, x, y in
            if let (_, n) = places(Double(swatches.width)).first(where: { $0.0.contains(CGPoint(x: x, y: y)) }) { chosen = n; settle() }
        }
        window.track { [unowned self] in
            _ = m.consoles
            (info, selected, chosen, palette) = (Info(), nil, 0, 0)
            consoleOff.isVisible = !m.isOn
            picture.show(nil)
            settle()
        }
        poll(both, { Machine.shared.paused ? 300 : 100 }, { [unowned self] in
            let a = asked
            return { s in (a, Self.draw(s, a), Self.look(s)) }
        }) { [unowned self] (a: Asked, i: CGImage?, n: Info) in
            // (Something else may have been asked for since.)
            guard a == asked else { return }
            VideoWindow.answered = m.host
            if tab != .colours { picture.show(i) }
            let old = info.sprites
            info = n
            if n.sprites != old { sprites.reload(count: n.sprites.count) }
            settle()
        }
        changed()
    }

    private var asked: Asked { Asked(tab: tab, plane: plane, layer: layer, palette: palette) }
    nonisolated private static func draw(_ s: Pocket, _ a: Asked) -> CGImage? {
        let (what, with): (String, JSON) = switch a.tab {
        case .maps: ("map", ["plane": a.plane])
        case .tiles: ("tiles", ["layer": a.layer, "palette": a.palette, "columns": 16])
        case .sprites: ("sprites", [:])
        case .colours: ("palette", [:])
        }
        return s.picture(of: what, with).flatMap { CGImage.pixels($0.pixels, width: $0.width, height: $0.height, alpha: true) }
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

    /// Another tab, or another thing in it.
    private func changed() {
        at = nil
        left.visible = tab == .colours ? "colours" : "picture"
        right.visible = tab.rawValue
        picture.show(nil)
        settle()
    }
    private var shown: Plane? { info.planes.indices.contains(plane - 1) ? info.planes[plane - 1] : nil }
    private func say() {
        title.subtitle = !m.isOn ? "" : at.map { p in
            switch tab {
            case .tiles: let t = p.y / 8 * 16 + p.x / 8; return t < 512 ? String(format: "Tile $%03X, at $%04X", t, 0xA000 + t * 16) : ""
            case .sprites: return "Sprite \(p.y / 8 * 16 + p.x / 8)"
            default: return "\(p.x), \(p.y)"
            }
        } ?? (info.planes.isEmpty ? "" : "160 × 152")
    }
    /// Brings everything at the side up to date.
    private func settle() {
        guard !settling else { return }
        settling = true
        defer { settling = false }
        say()
        picture.area.queueDraw()
        switch tab {
        case .maps: facts.show([shown.map { b in Facts("On the Screen", [("Kept at", String(format: "$%04X", b.address)), ("Scrolled", "\(b.scroll[0]), \(b.scroll[1])"), ("Of the two", b.front ? "it’s in front" : "it’s behind")]) }])
        case .tiles: gtk_spin_button_set_range(cast(palettes.widget), 0, info.greys ? 1 : 15)
        case .sprites: break
        case .colours:
            let c = colour, k = info.raw.indices.contains(chosen) ? info.raw[chosen] : 0, each = info.greys ? 8 : 64
            colourFacts.show([Facts("Colour \(chosen)", info.greys ? [("Shade", "\(k & 7), of 0 to 7")] : [("Red, green, blue", "\(k & 15), \(k >> 4 & 15), \(k >> 8 & 15)"), ("As it’s kept", String(format: "$%04X at $%04X", k, 0x8200 + chosen * 2))])])
            colourNote.text = "\(["Sprites", "Plane 1", "Plane 2"][min(2, chosen / each)]), palette \(chosen % each / 4), colour \(chosen % 4)." + (chosen % 4 == 0 ? " A tile’s colour 0 is clear, so this one’s never seen." : "")
            gtk_widget_set_visible(cast(picker), info.greys ? 0 : 1)
            var v = GdkRGBA(red: Float(c >> 16 & 255) / 255, green: Float(c >> 8 & 255) / 255, blue: Float(c & 255) / 255, alpha: 1)
            if let now = gtk_color_dialog_button_get_rgba(cast(picker)), gdk_rgba_equal(now, &v) == 0 { gtk_color_dialog_button_set_rgba(cast(picker), &v) }
            swatches.queueDraw()
            one.queueDraw()
        }
    }

    /// What of the plane's on the screen: it goes round. Or the sprite that's chosen.
    private func over(_ c: Cairo, _ dot: Double) {
        if tab == .maps, frame, picture.image != nil {
            let s = shown?.scroll ?? [0, 0]
            c.rectangle(0, 0, 256 * dot, 256 * dot)
            c.clip()
            c.color(1, 0.85, 0.1)
            for i in 0..<4 { c.rectangle(Double(s[0] - i % 2 * 256) * dot + 0.75, Double(s[1] - i / 2 * 256) * dot + 0.75, 160 * dot - 1.5, 152 * dot - 1.5); c.stroke(width: 1.5) }
        }
        if tab == .sprites, let n = selected { c.accent(); c.rectangle(Double(n % 16) * 8 * dot + 1, Double(n / 16) * 8 * dot + 1, 8 * dot - 2, 8 * dot - 2); c.stroke(width: 2) }
    }

    // MARK: Colours

    private var colour: Int { info.colours.indices.contains(chosen) ? info.colours[chosen] : 0 }
    private func places(_ w: Double) -> [(CGRect, Int)] {
        let across = info.greys ? 8 : 16, each = (w + 3) / Double(across) - 3, down = each / 1.4
        return info.colours.indices.map { n in (CGRect(x: Double(n % across) * (each + 3), y: Double(n / across) * (down + 3), width: each, height: down), n) }
    }
    private func drawColours(_ c: Cairo, _ w: Double, _ h: Double) {
        for (r, n) in places(w) {
            c.paint(Paint(info.colours[n]))
            c.roundedRectangle(r.minX, r.minY, r.width, r.height, radius: 3)
            c.fill()
            if n == chosen { c.color(1, 1, 1); c.roundedRectangle(r.minX + 1.25, r.minY + 1.25, r.width - 2.5, r.height - 2.5, radius: 3); c.stroke(width: 2.5) }
        }
    }

    // MARK: The side

    private func sides() {
        func note(_ s: String) -> Widget { Label(s, style: "dim-label").xalign(0).wrap() }
        func page(_ w: [Widget]) -> Widget { ScrolledWindow(Box(.vertical, spacing: 14) { w }.margin(16), horizontal: GTK_POLICY_NEVER) }
        func line(_ n: String, _ w: Widget) -> Widget { Box(.horizontal, spacing: 8) { Label(n).xalign(0).expand(horizontal: true); w } }
        let layers = ["sprites", "plane1", "plane2"]
        palettes.object.on("value-changed") { [unowned self] in if !settling { palette = Int(palettes.value) } }
        right.add(page([ToggleGroup(["Plane 1", "Plane 2"]) { [unowned self] in plane = $0 + 1; changed() }.accessibleLabel("Plane"), facts.box, CheckButton("Show what’s on the screen", isOn: true) { [unowned self] in frame = $0; picture.area.queueDraw() }, ChipsWindow.layers(),
                        note("The yellow frame’s where the top line is. Each line can be scrolled by itself, and a program can move it all on the way down.")]), name: "Planes")
        right.add(page([ToggleGroup(["Sprites", "Plane 1", "Plane 2"], selected: 1) { [unowned self] in layer = layers[$0]; palettes.value = 0 }.accessibleLabel("As"), line("Palette", palettes),
                        note("There are 512 tiles, of three colours and clear, for the planes and the sprites to share. A tile says nothing of its colours: whatever shows it chooses a palette, and each layer has its own.")]), name: "Tiles")
        let s = { [unowned self] (n: Int) in info.sprites.indices.contains(n) ? info.sprites[n] : Sprite() }
        sprites.column("", width: 34) { "\(s($0).id)" }
        sprites.column("Where", width: 100) { "\(s($0).x), \(s($0).y)" + (s($0).visible ? "" : " –") }
        sprites.column("Tile", width: 50, monospace: true) { String(format: "$%03X", s($0).tile) }
        sprites.column("Pal", width: 36) { "\(s($0).palette)" }
        sprites.column("Place", width: 66) { ["hidden", "behind", "between", "in front"][s($0).priority & 3] }
        sprites.column("", width: 36) { s($0).notes }
        sprites.onSelectionChanged { [unowned self] in if let n = $0.first { selected = n; picture.area.queueDraw() } }
        right.add(ScrolledWindow(sprites), name: "Sprites")
        GObjectRef(picker).onChange("rgba") { [unowned self] in
            guard !settling, let c = gtk_color_dialog_button_get_rgba(cast(picker))?.pointee else { return }
            let v = [c.red, c.green, c.blue].enumerated().reduce(0) { $0 | Int(($1.element * 15).rounded()) << ($1.offset * 4) }
            m.debugger.run("poke", ["space": "video", "address": 0x200 + chosen * 2, "value": v, "size": 2])
        }
        right.add(page([one, colourFacts.box, Widget(cast(picker) as WidgetPointer).tooltip("Change it"), colourNote]), name: "Colours")
    }
}
