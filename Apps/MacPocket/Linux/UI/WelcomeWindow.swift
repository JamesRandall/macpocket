import PocketKit
import CGtk
import Foundation

/// The first thing MacPocket shows (unless Preferences says otherwise): its
/// three parts, the console, the Game Library and the debugger, and things
/// worth trying.
@MainActor
enum WelcomeWindow {
    private static var m: Machine { .shared }
    private static func go(_ run: () -> Void) { run(); Windows.dismiss(.welcome) }
    private static func play(_ n: Int) { if let u = Included.all[n].url { m.open(u) } }

    static func make() -> Window {
        let hero = Box(.horizontal, spacing: 32) {
            Box(.vertical, spacing: 12) {
                Label("Welcome to", style: "title-2", "dim-label").xalign(0)
                Label(App.name, style: "hero").xalign(0)
                Label("The Neo Geo Pocket and Pocket Color, on your computer. Put a cartridge in and play, look through your library, or take the whole machine apart while it runs.", style: "title-4", "dim-label").xalign(0).wrap().maxWidthChars(48)
                StickAndButtons.make(20).align(horizontal: GTK_ALIGN_START)
            }.expand(horizontal: true).align(vertical: GTK_ALIGN_CENTER)
            LittleConsole.make().align(vertical: GTK_ALIGN_CENTER)
        }
        let cards = Box(.horizontal, spacing: 18) {
            card("first", "The Console", "In full colour, or as the first one was, in greys. Plug in a controller, or play from the keyboard. It looks as its little screen did, or as sharp as you like. Rewind when it goes wrong.", Art.cartridge()) {
                if let g = GameLibrary.shared.recent.first { Button("Continue \(g.title)") { go { m.open(g.url, resume: m.hasResume(g.url)) } }.tooltip("Pick up where you left off") }
                Button("Play Moth") { go { play(2) } }.tooltip("A little game that comes with \(App.name)")
                Button("Open a Cartridge…") { m.openCartridge() }.style("first").tooltip("A ROM: NGP, NGC or NPC, zipped or not. Or TLCS-900/H source")
            }
            card("second", "Game Library", "Drag in your ROMs, or a whole folder of them, and they’re sorted, named and ready. With the Pocket Classics, a Top 25 to look out on your shelves.", Art.covers()) {
                Button("Browse Games") { go { Windows.open(.library) } }.style("second")
            }
            card("third", "The Debugger", "Step forwards, or backwards. Watch memory, look inside video memory, silence a voice, hide a plane, patch code as it runs, and see which routine is eating the frame.", Art.code()) {
                Button("Look at Video Memory") { go { Windows.open(.console); Windows.open(.video) } }
                Button("Open the Debugger") { go { Windows.open(.console); Windows.open(.debugger) } }.style("third")
            }
        }.homogeneous()
        let explore = Box(.horizontal, spacing: 12) {
            tile("network-server-symbolic", "Let an AI drive", "Connect an agent with MCP") { Windows.open(.agentSetup) }
            tile("daytime-sunset-symbolic", "Watch the harbour", "A colour for every line") { go { play(1) } }
            tile("document-edit-symbolic", "Write something", "Open some source, and it runs") { go { play(0); Windows.open(.debugger) } }
            tile("starred-symbolic", "What’s new in \(WhatsNew.version)", "Everything in this version", new: WhatsNew.unseen) { Windows.open(.whatsNew) }
        }.homogeneous()
        let all = LaunchScreen.allCases
        let launch = DropDown(all.map(\.title), selected: all.firstIndex(of: LaunchScreen.preference) ?? 0) { AppSettings.store.set(all[$0].rawValue, forKey: LaunchScreen.key) }
        let footer = Box(.horizontal, spacing: 10) {
            Label("When \(App.name) opens, show", style: "dim-label")
            launch
            Spacer()
            Label("Menu ▸ Welcome to \(App.name) brings this back.", style: "dim-label")
        }
        let body = Box(.vertical, spacing: 24) { hero; cards; Label("Things to Try", style: "heading", "dim-label").xalign(0); explore; footer }.margin(top: 0, bottom: 22, start: 36, end: 36)
        let w = toolWindow("Welcome to \(App.name)", 1080, 960, header: HeaderBar(title: Label("")), ScrolledWindow(body, horizontal: GTK_POLICY_NEVER).expand())
        w.style("home")
        // (It's dark whatever the rest of the desktop is.)
        w.minimumSize(width: 900, height: 480)
        body.onDropFiles { u, _, _ in
            guard let f = u.first(where: Machine.canOpen) else { return false }
            go { m.open(f) }
            return true
        }
        // A cartridge chosen from here has gone in.
        let before = m.consoles
        w.track { if m.consoles != before { MainLoop.after(0) { w.close() } } }
        return w
    }

    private static func card(_ style: String, _ title: String, _ blurb: String, _ art: Widget, @WidgetList _ actions: () -> [Widget]) -> Widget {
        Box(.vertical, spacing: 12) {
            art.size(height: 132)
            Label(title, style: "title-2").xalign(0)
            Label(blurb, style: "dim-label").xalign(0).wrap().align(vertical: GTK_ALIGN_START).expand(vertical: true)
            Box(.vertical, spacing: 8, actions)
        }.style("home-card", style)
    }
    private static func tile(_ icon: String, _ title: String, _ detail: String, new: Bool = false, _ run: @escaping () -> Void) -> Widget {
        Button(child: Box(.horizontal, spacing: 12) {
            Icon(icon, size: 22)
            Box(.vertical, spacing: 2) { Label(title, style: "heading").xalign(0).ellipsize(); Label(detail, style: "caption", "dim-label").xalign(0).ellipsize() }.expand(horizontal: true)
            if new { Label("New", style: "new").align(vertical: GTK_ALIGN_CENTER) }
        }, run).style("explore")
    }
}

/// Something that moves, drawn so many times a second while it can be seen.
@MainActor
func moving(_ width: Int32, _ height: Int32, _ perSecond: Double, _ draw: @escaping @MainActor (Cairo, Double, Double, Double) -> Void) -> DrawingArea {
    let from = Date.now.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 3600), started = CACurrentMediaTime()
    let d = DrawingArea(width: width, height: height) { c, w, h in draw(c, w, h, from + CACurrentMediaTime() - started) }
    var last = 0.0
    d.onTick { _ in
        let t = CACurrentMediaTime()
        if t - last >= 1 / perSecond - 0.004 { last = t; d.queueDraw() }
        return true
    }
    return d.canTarget(false)
}

extension Cairo {
    /// Fills what's been drawn, from a point outwards.
    func glow(_ at: (Double, Double), _ radius: Double, _ colours: [(Paint, Double)]) {
        let p = cairo_pattern_create_radial(at.0, at.1, 0, at.0, at.1, radius)
        for (i, c) in colours.enumerated() { cairo_pattern_add_color_stop_rgba(p, Double(i) / Double(max(1, colours.count - 1)), c.0.r, c.0.g, c.0.b, c.1) }
        cairo_set_source(context, p)
        cairo_fill(context)
        cairo_pattern_destroy(p)
    }
    /// Words, about a point.
    func text(_ s: String, about x: Double, _ y: Double, font: String) { let m = measure(s, font: font); text(s, x: x - m.width / 2, y: y - m.height / 2, font: font) }
}
private func grey(_ v: Double) -> Paint { Paint(v, v, v) }

/// A stick that leans, and the two buttons.
@MainActor
enum StickAndButtons {
    static func make(_ s: Double) -> Widget {
        let big = s * 1.7
        return moving(Int32(s * 6.1), Int32(s * 1.9), 8) { c, _, h, t in
            let a = Double(Int(t / 0.7) % 8) * .pi / 4, y = h / 2, x = big / 2 + 1
            c.paint(Look.night); c.circle(x, y, radius: big / 2); c.fill()
            c.paint(Look.slate); c.circle(x, y, radius: big * 0.46); c.stroke(width: big * 0.08)
            let (sx, sy, r) = (x + cos(a) * big * 0.11, y + sin(a) * big * 0.11, big * 0.28)
            c.circle(sx, sy, radius: r)
            c.glow((sx - r * 0.3, sy - r * 0.5), big * 0.5, [(Look.mist, 1), (Look.slate, 1)])
            for (i, l) in ["A", "B"].enumerated() {
                let bx = big + s * (1.35 + 2 * Double(i)), by = y + (i == 0 ? s * 0.2 : -s * 0.2), r = s * 0.65
                c.circle(bx, by, radius: r)
                c.glow((bx - r * 0.3, by - r * 0.5), s, [(grey(0.42), 1), (grey(0.16), 1)])
                c.paint(Look.mist)
                c.text(l, about: bx, by, font: "Sans Heavy \(Int(s * 0.66))px")
            }
        }.align(horizontal: GTK_ALIGN_CENTER)
    }
}

/// A small slate-blue console with a stick that clicks round, being played.
@MainActor
enum LittleConsole {
    static func make() -> Widget {
        moving(440, 272, 30) { c, w, h, t in
            let (x0, y0, wide, high) = ((w - 430) / 2, 4.0, 430.0, 250.0)
            for i in 1...8 { c.color(0, 0, 0, 0.06); c.roundedRectangle(x0 - Double(i) / 2, y0 + 8 - Double(i) / 2, wide + Double(i), high + Double(i), radius: 46 + Double(i) / 2); c.fill() }
            c.roundedRectangle(x0, y0, wide, high, radius: 46)
            c.shade((x0, y0), (x0 + wide, y0 + high), [(Paint(0.47, 0.59, 0.77), 1), (Look.slate, 1), (Paint(0.20, 0.28, 0.43), 1)])
            c.color(1, 1, 1, 0.3); c.roundedRectangle(x0 + 0.75, y0 + 0.75, wide - 1.5, high - 1.5, radius: 45.5); c.stroke(width: 1.5)
            let a = path(t), b = path(t + 0.12), middle = y0 + high / 2
            stick(c, x0 + 6 + 53, middle - 12, (atan2(b.y - a.y, b.x - a.x) / (.pi / 4)).rounded() * .pi / 4)
            let (sx, sy) = (x0 + 112, middle - (174.8 + 24) / 2)
            c.color(0.07, 0.08, 0.11); c.roundedRectangle(sx, sy, 202, 198.8, radius: 13); c.fill()
            c.color(1, 1, 1, 0.12); c.roundedRectangle(sx + 0.5, sy + 0.5, 201, 197.8, radius: 12.5); c.stroke(width: 1)
            c.save()
            c.translate(sx + 9, sy + 9)
            c.rectangle(0, 0, 184, 174.8)
            c.clip()
            scene(c, 184, 174.8, t)
            c.restore()
            buttons(c, x0 + 314 + 51, middle, t)
        }.accessibleLabel("A small blue console with a round stick, and on its screen a moth going from lamp to lamp")
    }

    /// Where the moth is, going round its lamps: and so which way the stick leans.
    private static func path(_ t: Double) -> CGPoint { CGPoint(x: 80 + sin(t * 0.9) * 52 + sin(t * 2.3) * 8, y: 66 + sin(t * 1.35 + 0.6) * 34 + cos(t * 2.9) * 6) }

    /// A moth, out of dots, wings open or closed.
    static func moth(_ c: Cairo, x: Double, y: Double, dot: Double, open: Bool) {
        let rows = open ? ["#.......#", "##.o.o.##", "###.#.###", ".#######.", "..##o##..", ".##.#.##.", ".#..#..#."] : ["...o.o...", "..#.#.#..", "..#####..", "..##o##..", "..#####..", "...###...", "....#...."]
        for (j, r) in rows.enumerated() {
            for (i, k) in r.enumerated() where k != "." {
                c.paint(k == "o" ? Paint(0.95, 0.66, 0.36) : Paint(0.93, 0.90, 0.82))
                c.rectangle(x + (Double(i) - 4.5) * dot, y + (Double(j) - 3.5) * dot, dot + 0.3, dot + 0.3)
                c.fill()
            }
        }
    }

    private static func scene(_ c: Cairo, _ w: Double, _ h: Double, _ t: Double) {
        let px = w / 160
        func dot(_ x: Double, _ y: Double, _ w: Double, _ h: Double, _ p: Paint, _ a: Double = 1) { c.paint(p, a); c.rectangle(x.rounded() * px, y.rounded() * px, w * px + 0.4, h * px + 0.4); c.fill() }
        for y in stride(from: 0.0, to: 152, by: 4) {
            let f = y / 152
            dot(0, y, 160, 4, Paint(0.05 + f * 0.13, 0.07 + f * 0.16, 0.17 + f * 0.24))
        }
        for i in 0..<34 { dot(Double((i * 47 + 13) % 160), Double((i * 29 + 7) % 96), 1, 1, grey(1), (Int(t * 2) + i) % 9 == 0 ? 0.2 : 0.65) }
        // Hedges, two deep, and the ground.
        for x in stride(from: 0.0, to: 160, by: 2) {
            let far = 104 - ((sin(x * 0.09) + sin(x * 0.23 + 2)) * 4).rounded(), near = 122 - ((sin(x * 0.13 + 1) + sin(x * 0.37)) * 3).rounded()
            dot(x, far, 2, 152 - far, Paint(0.10, 0.20, 0.27))
            dot(x, near, 2, 152 - near, Paint(0.06, 0.13, 0.17))
        }
        let m = path(t)
        for (i, l) in [(30.0, 84.0), (82, 68), (132, 88)].enumerated() {
            // Lit for a while after the moth's been by.
            let near = (0..<60).contains { let p = path(t - Double($0) * 0.08); return abs(p.x - l.0) < 13 && abs(p.y - l.1) < 22 }
            dot(l.0 - 1, l.1 + 6, 2, 60, Paint(0.20, 0.25, 0.33))
            if near {
                for (r, a) in [(22.0, 0.10), (15, 0.14), (9, 0.24)] {
                    let q = r + Double((Int(t * 6) + i) % 2)
                    for y in stride(from: -q, through: q, by: 1) { let w = (q * q - y * y).squareRoot().rounded(); c.paint(Paint(1, 0.78, 0.38), a); c.rectangle((l.0 - w) * px, (l.1 + y) * px, w * 2 * px, px); c.fill() }
                }
            }
            dot(l.0 - 4, l.1 - 5, 8, 11, near ? Paint(1, 0.9, 0.6) : Paint(0.23, 0.28, 0.38))
            dot(l.0 - 5, l.1 - 7, 10, 2, Look.copper)
            dot(l.0 - 5, l.1 + 6, 10, 2, Look.copper)
        }
        moth(c, x: m.x * px, y: m.y * px, dot: px * 1.6, open: Int(t * 10) % 2 == 0)
        for i in 1..<5 { let p = path(t - Double(i) * 0.11); dot(p.x + Double(i % 2) * 2, p.y + 6 + Double(i) * 1.5, 1, 1, Paint(1, 0.85, 0.5), 0.8 - Double(i) * 0.15) }
        // The spaces between its dots.
        c.color(0, 0, 0, 0.2)
        for k in stride(from: 0, to: w, by: px) { c.rectangle(k, 0, 0.4, h); c.rectangle(0, k, w, 0.4) }
        c.fill()
    }

    private static func stick(_ c: Cairo, _ x: Double, _ y: Double, _ lean: Double) {
        c.color(0.16, 0.22, 0.34); c.circle(x, y, radius: 39); c.fill()
        c.color(1, 1, 1, 0.18); c.circle(x, y, radius: 38.5); c.stroke(width: 1)
        for i in 0..<8 {
            let a = Double(i) * .pi / 4
            if abs(cos(a) - cos(lean)) + abs(sin(a) - sin(lean)) < 0.1 { c.paint(Look.copper) } else { c.color(0, 0, 0, 0.4) }
            c.circle(x + cos(a) * 33, y + sin(a) * 33, radius: 2); c.fill()
        }
        let (sx, sy) = (x + cos(lean) * 7, y + sin(lean) * 7)
        c.color(0, 0, 0, 0.3); c.circle(sx, sy + 3, radius: 25); c.fill()
        c.circle(sx, sy, radius: 24); c.glow((sx - 7, sy - 11), 34, [(grey(0.44), 1), (grey(0.12), 1)])
        c.color(0, 0, 0, 0.4); c.circle(sx, sy, radius: 15.5); c.stroke(width: 3)
    }

    private static func buttons(_ c: Cairo, _ x: Double, _ middle: Double, _ t: Double) {
        for i in 0..<2 {
            let down = i == 0 && t.truncatingRemainder(dividingBy: 2.7) < 0.18, bx = x + (i == 0 ? -20 : 20), by = middle - 33 + (i == 0 ? 9 : -9)
            c.color(0, 0, 0, 0.3); c.circle(bx, by + (down ? 1 : 3), radius: 17.5); c.fill()
            c.circle(bx, by, radius: 17); c.glow((bx - 5, by - 7), 24, [(grey(down ? 0.28 : 0.44), 1), (grey(0.12), 1)])
            c.color(1, 1, 1, 0.6)
            c.text(i == 0 ? "A" : "B", about: bx, by, font: "Sans Heavy 13px")
        }
        // The speaker.
        c.color(0, 0, 0, 0.45)
        for r in 0..<4 { let n = r % 3 == 0 ? 4 : 6; for i in 0..<n { c.circle(x + (Double(i) - Double(n - 1) / 2) * 9, middle + 22 + Double(r) * 9, radius: 2); c.fill() } }
    }
}

@MainActor
private enum Art {
    private static func back(_ c: Cairo, _ w: Double, _ h: Double, _ a: Paint, _ b: Paint, _ from: Double, _ to: Double) {
        c.roundedRectangle(0, 0, w, h, radius: 12)
        c.clip()
        c.rectangle(0, 0, w, h)
        c.shade((0, 0), (w, h), [(a, from), (b, to)])
    }
    /// A cartridge, going in.
    static func cartridge() -> Widget {
        moving(200, 132, 30) { c, w, h, t in
            back(c, w, h, Look.copper, Look.slate, 0.38, 0.16)
            let x = w / 2 - 53, y = h - 96 + 5 * sin(t * 1.3)
            for i in 1...5 { c.color(0, 0, 0, 0.08); c.roundedRectangle(x - Double(i), y + 4 - Double(i), 106 + Double(i) * 2, 104 + Double(i) * 2, radius: 9 + Double(i)); c.fill() }
            c.roundedRectangle(x, y, 106, 104, radius: 9)
            c.shade((0, y), (0, y + 104), [(grey(0.34), 1), (grey(0.2), 1)])
            c.color(1, 1, 1, 0.16); c.roundedRectangle(x + 0.5, y + 0.5, 105, 103, radius: 8.5); c.stroke(width: 1)
            c.color(0, 0, 0, 0.35)
            for i in 0..<2 { c.roundedRectangle(x + 23, y + 6 + Double(i) * 5, 60, 2, radius: 1); c.fill() }
            // Its label: a moth, and the lamp it's after.
            let (lx, ly) = (x + 9, y + 19)
            c.save()
            c.roundedRectangle(lx, ly, 88, 58, radius: 4)
            c.clip()
            c.rectangle(lx, ly, 88, 58)
            c.shade((0, ly), (0, ly + 58), [(Look.night, 1), (Look.slate, 1)])
            c.circle(lx + 68, ly + 19, radius: 22); c.glow((lx + 68, ly + 19), 22, [(Paint(1, 0.88, 0.55), 1), (Look.copper, 0)])
            LittleConsole.moth(c, x: lx + 88 * 0.36, y: ly + 58 * 0.56 + sin(t * 2.4) * 3, dot: 2.6, open: Int(t * 9) % 2 == 0)
            c.restore()
            c.roundedRectangle(w / 2 - 115, h - 24, 230, 40, radius: 14)
            c.shade((0, h - 24), (0, h), [(Look.slate, 1), (Paint(0.22, 0.31, 0.46), 1)])
            c.color(0, 0, 0, 0.75); c.roundedRectangle(w / 2 - 59, h - 22, 118, 5, radius: 2.5); c.fill()
        }
    }
    /// Some covers, fanned out: the user's own, or the Classics'.
    static func covers() -> Widget {
        let l = GameLibrary.shared, mine = l.games.filter { l.cover($0) != nil }.prefix(5)
        let all: [Cover.What] = mine.count >= 5 ? mine.map { .of($0) } : [6, 3, 1, 2, 17].map { .of(Classic.all[$0]) }
        return DrawingArea(width: 200, height: 132) { c, w, h in
            back(c, w, h, Look.slate, Look.night, 0.6, 0.1)
            for i in [0, 4, 1, 3, 2] {
                let place = Double(i) - 2
                c.save()
                c.translate(w / 2 + place * 42, h / 2 + 48 + abs(place) * 7)
                cairo_rotate(c.context, place * 9 * .pi / 180)
                c.translate(-42, -84)
                c.color(0, 0, 0, 0.35); c.roundedRectangle(-2, 0, 88, 88, radius: 7); c.fill()
                c.roundedRectangle(0, 0, 84, 84, radius: 5)
                c.clip()
                Cover.draw(c, all[i], 84, 84)
                c.restore()
            }
        }.canTarget(false)
    }
    /// Code scrolling past a breakpoint.
    private static let lines = ["ld      xix,Ship", "ld      wa,(Speed)", "add     (xix),wa", "calr    DrawSprites", "cp      (Lives),0", "jr      z,GameOver", "ldirw", "bit     6,(Pressed)", "jr      nz,Pause", "djnz    b,Next", "ei      0", "jr      Loop"]
    static func code() -> Widget {
        moving(200, 132, 4) { c, w, h, t in
            back(c, w, h, Look.mist, Look.slate, 0.3, 0.06)
            for row in 0..<7 {
                let i = (Int(t / 0.8) + row) % lines.count, y = h / 2 + (Double(row) - 3.5) * 18, font = "Monospace 12px"
                if row == 3 { c.paint(Look.mist); c.rectangle(0, y, w, 18); c.fill() }
                if i == 4 { c.paint(Look.copper); c.circle(16, y + 9, radius: 4); c.fill() }
                c.color(1, 1, 1, 0.35); if row == 3 { c.color(0, 0, 0, 0.5) }; c.text(String(format: "%06X", 0x200A40 + i * 3), x: 28, y: y + 1, font: font)
                if row == 3 { c.color(0, 0, 0) } else { c.color(1, 1, 1, 0.85) }
                c.text(lines[i], x: 84, y: y + 1, font: font)
            }
        }
    }
}
