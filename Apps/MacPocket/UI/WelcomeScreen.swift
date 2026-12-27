import SwiftUI

/// The first thing MacPocket shows (unless Settings says otherwise): its
/// three parts, the console, the Game Library and the debugger, and things
/// worth trying. (After MacBeeb's and MacArch's.)
struct WelcomeScreen: View {
    static let title = "Welcome to MacPocket"
    @AppStorage(LaunchScreen.key, store: AppSettings.store) private var launch = LaunchScreen.preference
    @State private var library = GameLibrary.shared
    @State private var unseen = WhatsNew.unseen

    var body: some View {
        VStack(alignment: .leading, spacing: 26) {
            hero
            HStack(alignment: .top, spacing: 18) { consoleCard; gamesCard; debugCard }
                .fixedSize(horizontal: false, vertical: true)
            explore
            footer
        }
        .padding(.horizontal, 36).padding(.top, 30).padding(.bottom, 22)
        .frame(width: 1060)
        .background(HomeBackground())
        .preferredColorScheme(.dark)
        .dropDestination(for: URL.self) { urls, _ in
            guard let u = urls.first(where: Machine.canOpen) else { return false }
            go { Machine.shared.open(u) }
            return true
        }
    }

    private func go(_ action: () -> Void) {
        action()
        Windows.dismiss?(id: Windows.ID.welcome.rawValue)
    }

    // MARK: Hero

    private var hero: some View {
        HStack(alignment: .center, spacing: 32) {
            VStack(alignment: .leading, spacing: 12) {
                Text("Welcome to").font(.title2.weight(.medium)).foregroundStyle(.secondary)
                Text("MacPocket")
                    .font(.system(size: 64, weight: .heavy, design: .rounded))
                    .foregroundStyle(LinearGradient(colors: [.white, Color(white: 0.78)], startPoint: .top, endPoint: .bottom))
                Text("The Neo Geo Pocket and Pocket Color, on your Mac. Put a cartridge in and play, look through your library, or take the whole machine apart while it runs.")
                    .font(.title3).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: 470, alignment: .leading)
                StickAndButtons().padding(.top, 4)
            }
            Spacer(minLength: 0)
            LittleConsole().frame(width: 430, height: 250)
        }
    }

    // MARK: The three parts

    private var consoleCard: some View {
        WelcomeCard(colour: Theme.copper, symbol: "gamecontroller", title: "The Console",
                    blurb: "In full colour, or as the first one was, in greys. Plug in a controller, or play from the keyboard. It looks as its little screen did, or as sharp as you like. Rewind when it goes wrong.") {
            CartridgeArt()
        } actions: {
            if let g = library.recent.first {
                Button { go { Machine.shared.open(g.url, resume: Machine.shared.hasResume(g.url)) } } label: {
                    Label("Continue \(g.title)", systemImage: "play.fill").lineLimit(1).frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered).controlSize(.large)
                .help("Pick up where you left off")
            }
            Button { if let u = Included.all[2].url { go { Machine.shared.open(u) } } } label: { Label("Play Moth", systemImage: "moon.stars").frame(maxWidth: .infinity) }
                .buttonStyle(.bordered).controlSize(.large)
                .help("A little game that comes with MacPocket")
            Button { let m = Machine.shared; m.openCartridge(); if m.isOn { go {} } } label: { Label("Open a Cartridge…", systemImage: "square.and.arrow.down").frame(maxWidth: .infinity) }
                .buttonStyle(.borderedProminent).tint(Theme.copper).controlSize(.large)
                .help("A ROM: NGP, NGC or NPC, zipped or not. Or TLCS-900/H source")
        }
    }

    private var gamesCard: some View {
        WelcomeCard(colour: Theme.slate, symbol: "books.vertical", title: "Game Library",
                    blurb: "Drag in your ROMs, or a whole folder of them, and they’re sorted, named and ready. With the Pocket Classics, a Top 25 to look out on your shelves.") {
            CoverFan()
        } actions: {
            Button { go { Windows.open(.library) } } label: { Label("Browse Games", systemImage: "gamecontroller").frame(maxWidth: .infinity) }
                .buttonStyle(.borderedProminent).tint(Theme.slate).controlSize(.large)
        }
    }

    private var debugCard: some View {
        WelcomeCard(colour: Theme.mist, symbol: "ladybug", title: "The Debugger",
                    blurb: "Step forwards, or backwards. Watch memory, look inside video memory, silence a voice, hide a plane, patch code as it runs, and see which routine is eating the frame.") {
            CodeArt()
        } actions: {
            Button { go { Windows.open(.console); Windows.open(.video) } } label: { Label("Look at Video Memory", systemImage: "square.grid.3x3.square").frame(maxWidth: .infinity) }
                .buttonStyle(.bordered).controlSize(.large)
            Button { go { Windows.open(.console); Windows.open(.debugger) } } label: { Label("Open the Debugger", systemImage: "hammer").frame(maxWidth: .infinity) }
                .buttonStyle(.borderedProminent).tint(Theme.mist).controlSize(.large)
        }
    }

    // MARK: Explore

    private var explore: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Things to Try").font(.headline).foregroundStyle(.secondary)
            HStack(spacing: 12) {
                ExploreTile(symbol: "brain", colour: Theme.mist, title: "Let an AI drive", detail: "Connect an agent with MCP") { Windows.open(.agentSetup) }
                ExploreTile(symbol: "sailboat", colour: .yellow, title: "Watch the harbour", detail: "A colour for every line") { if let u = Included.all[1].url { go { Machine.shared.open(u) } } }
                ExploreTile(symbol: "hammer", colour: .orange, title: "Write something", detail: "Open some source, and it runs") {
                    if let u = Included.all[0].url { go { Machine.shared.open(u); Windows.open(.debugger) } }
                }
                ExploreTile(symbol: "gift", colour: Theme.copper, title: "What’s new in \(WhatsNew.version)", detail: "Everything in this version", badge: unseen ? "New" : nil) {
                    unseen = false
                    Windows.open(.whatsNew)
                }
            }
        }
    }

    private var footer: some View {
        HStack(spacing: 10) {
            Text("When MacPocket opens, show").foregroundStyle(.secondary)
            Picker("When MacPocket opens, show", selection: $launch) { ForEach(LaunchScreen.allCases) { Text($0.title).tag($0) } }.labelsHidden().fixedSize()
            Spacer()
            Text("Window ▸ Welcome to MacPocket brings this back.").font(.callout).foregroundStyle(.tertiary)
        }
    }
}

// MARK: - Pieces

private struct WelcomeCard<Art: View, Actions: View>: View {
    let colour: Color
    let symbol: String
    var fallback: String?
    let title: String
    let blurb: String
    @ViewBuilder var art: Art
    @ViewBuilder var actions: Actions
    @State private var hovering = false

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            art.frame(height: 132).frame(maxWidth: .infinity).clipShape(RoundedRectangle(cornerRadius: 12))
            HStack(spacing: 8) {
                Image(systemName: NSImage(systemSymbolName: symbol, accessibilityDescription: nil) == nil ? fallback ?? "square" : symbol).foregroundStyle(colour)
                Text(title).font(.title2.weight(.bold))
            }
            Text(blurb).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            VStack(spacing: 8) { actions }
        }
        .padding(16)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background { RoundedRectangle(cornerRadius: 18).fill(.white.opacity(hovering ? 0.085 : 0.055)) }
        .overlay {
            RoundedRectangle(cornerRadius: 18)
                .strokeBorder(LinearGradient(colors: [colour.opacity(hovering ? 0.9 : 0.45), .white.opacity(0.06)], startPoint: .top, endPoint: .bottom), lineWidth: 1.5)
        }
        .shadow(color: colour.opacity(hovering ? 0.35 : 0), radius: 22)
        .scaleEffect(hovering ? 1.012 : 1)
        .animation(.snappy(duration: 0.2), value: hovering)
        .onHover { hovering = $0 }
    }
}

private struct ExploreTile: View {
    let symbol: String, colour: Color, title: String, detail: String
    var badge: String?
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 12) {
                Image(systemName: symbol).font(.title2).foregroundStyle(colour).frame(width: 30)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.callout.weight(.semibold)).lineLimit(1)
                    Text(detail).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer(minLength: 0)
                if let badge { Text(badge).font(.caption.weight(.bold)).padding(.horizontal, 7).padding(.vertical, 3).background(colour, in: Capsule()) }
            }
            .padding(12)
            .frame(maxWidth: .infinity)
            .background(.white.opacity(hovering ? 0.09 : 0.05), in: RoundedRectangle(cornerRadius: 12))
            .overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(colour.opacity(hovering ? 0.7 : 0), lineWidth: 1.5) }
            .contentShape(RoundedRectangle(cornerRadius: 12))
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .animation(.snappy(duration: 0.15), value: hovering)
    }
}

private struct HomeBackground: View {
    var body: some View {
        ZStack {
            Theme.night
            RadialGradient(colors: [Theme.slate.opacity(0.42), .clear], center: UnitPoint(x: 0.05, y: 0), startRadius: 0, endRadius: 520)
            RadialGradient(colors: [Theme.copper.opacity(0.2), .clear], center: UnitPoint(x: 1, y: 0.15), startRadius: 0, endRadius: 560)
            RadialGradient(colors: [Theme.slate.opacity(0.2), .clear], center: UnitPoint(x: 0.5, y: 1.1), startRadius: 0, endRadius: 600)
        }
        .ignoresSafeArea()
    }
}

/// A stick that leans, and the two buttons.
struct StickAndButtons: View {
    var size = 20.0
    var body: some View {
        HStack(spacing: size * 0.7) {
            Stick(size: size * 1.7)
            ForEach(["A", "B"], id: \.self) { l in
                Circle().fill(RadialGradient(colors: [Color(white: 0.42), Color(white: 0.16)], center: UnitPoint(x: 0.35, y: 0.25), startRadius: 0, endRadius: size))
                    .frame(width: size * 1.3, height: size * 1.3)
                    .overlay { Text(l).font(.system(size: size * 0.66, weight: .heavy, design: .rounded)).foregroundStyle(Theme.mist) }
                    .offset(y: l == "A" ? size * 0.2 : -size * 0.2)
            }
        }
        .accessibilityHidden(true)
    }
    private struct Stick: View {
        let size: Double
        var body: some View {
            TimelineView(.periodic(from: .now, by: 0.7)) { c in
                let a = Double(Int(c.date.timeIntervalSinceReferenceDate / 0.7) % 8) * .pi / 4
                ZStack {
                    Circle().fill(Theme.night).overlay { Circle().strokeBorder(Theme.slate, lineWidth: size * 0.08) }
                    Circle().fill(RadialGradient(colors: [Theme.mist, Theme.slate], center: UnitPoint(x: 0.35, y: 0.25), startRadius: 0, endRadius: size * 0.5))
                        .frame(width: size * 0.56, height: size * 0.56)
                        .offset(x: cos(a) * size * 0.11, y: sin(a) * size * 0.11)
                        .animation(.spring(duration: 0.12), value: a)
                }.frame(width: size, height: size)
            }
        }
    }
}

/// A cartridge, going in.
private struct CartridgeArt: View {
    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 30)) { c in
            let t = c.date.timeIntervalSinceReferenceDate
            ZStack(alignment: .bottom) {
                LinearGradient(colors: [Theme.copper.opacity(0.38), Theme.slate.opacity(0.16)], startPoint: .topLeading, endPoint: .bottomTrailing)
                ZStack(alignment: .top) {
                    RoundedRectangle(cornerRadius: 9).fill(LinearGradient(colors: [Color(white: 0.34), Color(white: 0.2)], startPoint: .top, endPoint: .bottom))
                        .overlay { RoundedRectangle(cornerRadius: 9).strokeBorder(.white.opacity(0.16), lineWidth: 1) }
                    VStack(spacing: 3) { ForEach(0..<2) { _ in Capsule().fill(.black.opacity(0.35)).frame(width: 60, height: 2) } }.padding(.top, 6)
                    // Its label: a moth, and the lamp it's after.
                    RoundedRectangle(cornerRadius: 4)
                        .fill(LinearGradient(colors: [Theme.night, Theme.slate], startPoint: .top, endPoint: .bottom))
                        .overlay(alignment: .topTrailing) { Circle().fill(RadialGradient(colors: [Color(red: 1, green: 0.88, blue: 0.55), Theme.copper.opacity(0)], center: .center, startRadius: 3, endRadius: 22)).frame(width: 44, height: 44).offset(x: 2, y: -3) }
                        .overlay { Canvas { g, s in LittleConsole.moth(&g, x: s.width * 0.36, y: s.height * 0.56 + sin(t * 2.4) * 3, dot: 2.6, open: Int(t * 9) % 2 == 0) } }
                        .clipShape(RoundedRectangle(cornerRadius: 4))
                        .frame(width: 88, height: 58).padding(.top, 19)
                }
                .frame(width: 106, height: 104)
                .shadow(color: .black.opacity(0.5), radius: 10, y: 4)
                .offset(y: 8 + 5 * sin(t * 1.3))
                UnevenRoundedRectangle(topLeadingRadius: 14, topTrailingRadius: 14).fill(LinearGradient(colors: [Theme.slate, Theme.slate.opacity(0.7)], startPoint: .top, endPoint: .bottom))
                    .frame(width: 230, height: 24).overlay(alignment: .top) { Capsule().fill(.black.opacity(0.75)).frame(width: 118, height: 5).padding(.top, 2) }
            }
        }
        .accessibilityHidden(true)
    }
}

/// Some covers, fanned out: the user's own, or the Classics'.
private struct CoverFan: View {
    @State private var library = GameLibrary.shared
    var body: some View {
        ZStack {
            LinearGradient(colors: [Theme.slate.opacity(0.6), Theme.night.opacity(0.1)], startPoint: .topLeading, endPoint: .bottomTrailing)
            let mine = library.games.filter { library.cover($0) != nil }.prefix(5)
            ForEach(0..<5) { i in
                let place = Double(i) - 2
                Group {
                    if mine.count >= 5 { CoverView(game: mine[i]) } else { DrawnCover(classic: Classic.all[[6, 3, 1, 2, 17][i]]) }
                }
                .frame(width: 84, height: 84)
                .clipShape(RoundedRectangle(cornerRadius: 5))
                .shadow(color: .black.opacity(0.5), radius: 6, y: 3)
                .rotationEffect(.degrees(place * 9), anchor: .bottom)
                .offset(x: place * 42, y: abs(place) * 7 + 6)
                .zIndex(-abs(place))
            }
        }
        .accessibilityHidden(true)
    }
}

/// Code scrolling past a breakpoint.
private struct CodeArt: View {
    static let code = ["ld      xix,Ship", "ld      wa,(Speed)", "add     (xix),wa", "calr    DrawSprites", "cp      (Lives),0", "jr      z,GameOver", "ldirw", "bit     6,(Pressed)", "jr      nz,Pause", "djnz    b,Next", "ei      0", "jr      Loop"]
    var body: some View {
        TimelineView(.periodic(from: .now, by: 0.8)) { c in
            let n = Int(c.date.timeIntervalSinceReferenceDate / 0.8)
            ZStack(alignment: .leading) {
                LinearGradient(colors: [Theme.mist.opacity(0.3), Theme.slate.opacity(0.06)], startPoint: .topLeading, endPoint: .bottomTrailing)
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(0..<7) { row in
                        let i = (n + row) % Self.code.count
                        HStack(spacing: 8) {
                            Circle().fill(i == 4 ? Theme.copper : .clear).frame(width: 8, height: 8)
                            Text(String(format: "%06X", 0x200A40 + i * 3)).foregroundStyle(.white.opacity(0.35))
                            Text(Self.code[i]).foregroundStyle(row == 3 ? Color.black : .white.opacity(0.85)).lineLimit(1)
                            Spacer(minLength: 0)
                        }
                        .padding(.horizontal, 12)
                        .background(row == 3 ? Theme.mist : .clear)
                    }
                }
                .font(.system(size: 11.5, weight: .medium, design: .monospaced))
            }
        }
        .accessibilityHidden(true)
    }
}

/// A small slate-blue console with a stick that clicks round, being played.
struct LittleConsole: View {
    /// Where the moth is, going round its lamps: and so which way the stick leans.
    private static func path(_ t: Double) -> CGPoint { CGPoint(x: 80 + sin(t * 0.9) * 52 + sin(t * 2.3) * 8, y: 66 + sin(t * 1.35 + 0.6) * 34 + cos(t * 2.9) * 6) }

    /// A moth, out of dots, wings open or closed.
    static func moth(_ g: inout GraphicsContext, x: Double, y: Double, dot: Double, open: Bool) {
        let rows = open ? ["#.......#", "##.o.o.##", "###.#.###", ".#######.", "..##o##..", ".##.#.##.", ".#..#..#."] : ["...o.o...", "..#.#.#..", "..#####..", "..##o##..", "..#####..", "...###...", "....#...."]
        for (j, r) in rows.enumerated() {
            for (i, c) in r.enumerated() where c != "." {
                let e = CGRect(x: x + (Double(i) - 4.5) * dot, y: y + (Double(j) - 3.5) * dot, width: dot + 0.3, height: dot + 0.3)
                g.fill(Path(e), with: .color(c == "o" ? Color(red: 0.95, green: 0.66, blue: 0.36) : Color(red: 0.93, green: 0.90, blue: 0.82)))
            }
        }
    }

    private static func scene(_ g: inout GraphicsContext, _ s: CGSize, _ t: Double) {
        let px = s.width / 160
        func dot(_ x: Double, _ y: Double, _ w: Double, _ h: Double, _ c: Color) { g.fill(Path(CGRect(x: x.rounded() * px, y: y.rounded() * px, width: w * px + 0.4, height: h * px + 0.4)), with: .color(c)) }
        for y in stride(from: 0.0, to: 152, by: 4) {
            let f = y / 152
            dot(0, y, 160, 4, Color(red: 0.05 + f * 0.13, green: 0.07 + f * 0.16, blue: 0.17 + f * 0.24))
        }
        for i in 0..<34 { dot(Double((i * 47 + 13) % 160), Double((i * 29 + 7) % 96), 1, 1, .white.opacity((Int(t * 2) + i) % 9 == 0 ? 0.2 : 0.65)) }
        // Hedges, two deep, and the ground.
        for x in stride(from: 0.0, to: 160, by: 2) {
            let far = 104 - ((sin(x * 0.09) + sin(x * 0.23 + 2)) * 4).rounded(), near = 122 - ((sin(x * 0.13 + 1) + sin(x * 0.37)) * 3).rounded()
            dot(x, far, 2, 152 - far, Color(red: 0.10, green: 0.20, blue: 0.27))
            dot(x, near, 2, 152 - near, Color(red: 0.06, green: 0.13, blue: 0.17))
        }
        let m = path(t)
        for (i, l) in [(30.0, 84.0), (82, 68), (132, 88)].enumerated() {
            // Lit for a while after the moth's been by.
            let near = (0..<60).contains { let p = path(t - Double($0) * 0.08); return abs(p.x - l.0) < 13 && abs(p.y - l.1) < 22 }
            dot(l.0 - 1, l.1 + 6, 2, 60, Color(red: 0.20, green: 0.25, blue: 0.33))
            if near {
                for (r, a) in [(22.0, 0.10), (15, 0.14), (9, 0.24)] {
                    let q = r + Double((Int(t * 6) + i) % 2)
                    for y in stride(from: -q, through: q, by: 1) { let w = (q * q - y * y).squareRoot().rounded(); dot(l.0 - w, l.1 + y, w * 2, 1, Color(red: 1, green: 0.78, blue: 0.38).opacity(a)) }
                }
            }
            dot(l.0 - 4, l.1 - 5, 8, 11, near ? Color(red: 1, green: 0.9, blue: 0.6) : Color(red: 0.23, green: 0.28, blue: 0.38))
            dot(l.0 - 5, l.1 - 7, 10, 2, Theme.copper)
            dot(l.0 - 5, l.1 + 6, 10, 2, Theme.copper)
        }
        moth(&g, x: m.x * px, y: m.y * px, dot: px * 1.6, open: Int(t * 10) % 2 == 0)
        for i in 1..<5 { let p = path(t - Double(i) * 0.11); dot(p.x + Double(i % 2) * 2, p.y + 6 + Double(i) * 1.5, 1, 1, Color(red: 1, green: 0.85, blue: 0.5).opacity(0.8 - Double(i) * 0.15)) }
        // The spaces between its dots.
        var k = 0.0
        while k < s.width { g.fill(Path(CGRect(x: k, y: 0, width: 0.4, height: s.height)), with: .color(.black.opacity(0.2))); g.fill(Path(CGRect(x: 0, y: k, width: s.width, height: 0.4)), with: .color(.black.opacity(0.2))); k += px }
    }

    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 30)) { c in
            let t = c.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 3600)
            let a = Self.path(t), b = Self.path(t + 0.12)
            let lean = (atan2(b.y - a.y, b.x - a.x) / (.pi / 4)).rounded() * .pi / 4
            ZStack {
                RoundedRectangle(cornerRadius: 46, style: .continuous)
                    .fill(LinearGradient(colors: [Color(red: 0.47, green: 0.59, blue: 0.77), Theme.slate, Color(red: 0.20, green: 0.28, blue: 0.43)], startPoint: .topLeading, endPoint: .bottomTrailing))
                    .overlay { RoundedRectangle(cornerRadius: 46, style: .continuous).strokeBorder(LinearGradient(colors: [.white.opacity(0.55), .black.opacity(0.35)], startPoint: .top, endPoint: .bottom), lineWidth: 1.5) }
                    .shadow(color: .black.opacity(0.6), radius: 18, y: 10)
                HStack(spacing: 0) {
                    stick(lean).frame(width: 106)
                    Canvas { g, s in Self.scene(&g, s, t) }
                        .frame(width: 184, height: 174.8)
                        .padding(9).padding(.bottom, 6)
                        .background { RoundedRectangle(cornerRadius: 13).fill(Color(red: 0.07, green: 0.08, blue: 0.11)).overlay { RoundedRectangle(cornerRadius: 13).strokeBorder(.white.opacity(0.12), lineWidth: 1) } }
                    buttons(t).frame(maxWidth: .infinity)
                }
                .padding(.horizontal, 6)
            }
        }
        .accessibilityElement()
        .accessibilityLabel("A small blue console with a round stick, and on its screen a moth going from lamp to lamp")
    }

    private func stick(_ lean: Double) -> some View {
        ZStack {
            Circle().fill(Color(red: 0.16, green: 0.22, blue: 0.34)).frame(width: 78, height: 78).overlay { Circle().strokeBorder(.white.opacity(0.18), lineWidth: 1) }
            ForEach(0..<8) { i in
                let a = Double(i) * .pi / 4, here = abs(cos(a) - cos(lean)) + abs(sin(a) - sin(lean)) < 0.1
                Circle().fill(here ? Theme.copper : .black.opacity(0.4)).frame(width: 4, height: 4).offset(x: cos(a) * 33, y: sin(a) * 33)
            }
            Circle().fill(RadialGradient(colors: [Color(white: 0.44), Color(white: 0.12)], center: UnitPoint(x: 0.36, y: 0.28), startRadius: 0, endRadius: 34))
                .frame(width: 48, height: 48)
                .overlay { Circle().strokeBorder(.black.opacity(0.4), lineWidth: 3).padding(7) }
                .shadow(color: .black.opacity(0.5), radius: 4, y: 3)
                .offset(x: cos(lean) * 7, y: sin(lean) * 7)
        }
        .offset(y: -12)
    }

    private func buttons(_ t: Double) -> some View {
        VStack(spacing: 34) {
            ZStack {
                ForEach(0..<2) { i in
                    let down = i == 0 && t.truncatingRemainder(dividingBy: 2.7) < 0.18
                    Circle().fill(RadialGradient(colors: [Color(white: down ? 0.28 : 0.44), Color(white: 0.12)], center: UnitPoint(x: 0.36, y: 0.28), startRadius: 0, endRadius: 24))
                        .frame(width: 34, height: 34)
                        .shadow(color: .black.opacity(0.5), radius: down ? 1 : 3, y: down ? 1 : 3)
                        .overlay { Text(i == 0 ? "A" : "B").font(.system(size: 13, weight: .heavy, design: .rounded)).foregroundStyle(.white.opacity(0.6)) }
                        .offset(x: i == 0 ? -20 : 20, y: i == 0 ? 9 : -9)
                }
            }
            // The speaker.
            VStack(spacing: 5) { ForEach(0..<4) { r in HStack(spacing: 5) { ForEach(0..<(r % 3 == 0 ? 4 : 6), id: \.self) { _ in Circle().fill(.black.opacity(0.45)).frame(width: 4, height: 4) } } } }
        }
        .padding(.trailing, 8)
    }
}

/// What MacPocket shows when it opens.
enum LaunchScreen: String, CaseIterable, Identifiable {
    case welcome, console, library
    var id: String { rawValue }
    static let key = "launchScreen"
    var title: String {
        switch self {
        case .welcome: "The Welcome Screen"
        case .console: "The Console"
        case .library: "The Game Library"
        }
    }
    static var preference: LaunchScreen { AppSettings.store.string(forKey: key).flatMap(LaunchScreen.init) ?? .welcome }
    nonisolated static let atLaunch: LaunchScreen = AppSettings.store.string(forKey: key).flatMap(LaunchScreen.init) ?? .welcome
}

/// With the welcome screen as the opening screen, MacPocket's a place to
/// come back to: closing the last other window brings it back, and closing
/// that quits.
@MainActor
enum WelcomeReturn {
    static func start() {
        NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification, object: nil, queue: .main) { note in
            let title = (note.object as? NSWindow)?.title
            MainActor.assumeIsolated {
                guard LaunchScreen.preference == .welcome, !AppSettings.isSelfTest else { return }
                Task { @MainActor in
                    try? await Task.sleep(for: .milliseconds(400))
                    guard !NSApp.windows.contains(where: { $0.isVisible && !($0 is NSPanel) && $0.styleMask.contains(.titled) }) else { return }
                    if title == WelcomeScreen.title { NSApp.terminate(nil) } else { Windows.open(.welcome) }
                }
            }
        }
    }
}
