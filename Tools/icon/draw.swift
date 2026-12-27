// Draws the app icon's layers:  swiftc Tools/icon/draw.swift -o build/draw-icon && build/draw-icon
// (Apps/MacPocket/Resources/AppIcon.icon/icon.json puts them together.)
import AppKit

let out = URL(fileURLWithPath: "Apps/MacPocket/Resources/AppIcon.icon/Assets")
let size = 1024.0
func layer(_ name: String, _ draw: (CGContext) -> Void) {
    let c = CGContext(data: nil, width: Int(size), height: Int(size), bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    draw(c)
    try! NSBitmapImageRep(cgImage: c.makeImage()!).representation(using: .png, properties: [:])!.write(to: out.appendingPathComponent(name + ".png"))
}
func colour(_ r: Double, _ g: Double, _ b: Double, _ a: Double = 1) -> CGColor { CGColor(srgbRed: r, green: g, blue: b, alpha: a) }
func circle(_ c: CGContext, _ p: CGPoint, _ r: Double) { c.addEllipse(in: CGRect(x: p.x - r, y: p.y - r, width: r * 2, height: r * 2)) }
func shade(_ c: CGContext, _ a: CGColor, _ b: CGColor, from: CGPoint, to: CGPoint) {
    c.drawLinearGradient(CGGradient(colorsSpace: CGColorSpace(name: CGColorSpace.sRGB)!, colors: [a, b] as CFArray, locations: [0, 1])!, start: from, end: to, options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
}
let middle = CGPoint(x: 512, y: 512), leaning = Double.pi / 4

// The dish the stick sits in.
layer("dish") { c in
    c.saveGState()
    circle(c, middle, 372); c.clip()
    shade(c, colour(0.10, 0.14, 0.23), colour(0.23, 0.31, 0.47), from: CGPoint(x: 512, y: 884), to: CGPoint(x: 512, y: 140))
    c.restoreGState()
    c.setStrokeColor(colour(0.72, 0.84, 0.96, 0.55)); c.setLineWidth(10)
    circle(c, middle, 367); c.strokePath()
}

// Its eight clicks, and the one it's in.
layer("clicks") { c in
    for i in 0..<8 {
        let a = Double(i) * .pi / 4, here = i == 1, p = CGPoint(x: 512 + cos(a) * 306, y: 512 + sin(a) * 306)
        if here {
            for (r, f) in [(74.0, 0.16), (58, 0.24), (45, 0.4)] { c.setFillColor(colour(1, 0.62, 0.25, f)); circle(c, p, r); c.fillPath() }
        }
        c.setFillColor(here ? colour(1, 0.80, 0.48) : colour(0.52, 0.66, 0.84, 0.75))
        circle(c, p, here ? 31 : 20); c.fillPath()
    }
}

// The stick, leaned that way.
layer("stick") { c in
    let p = CGPoint(x: 512 + cos(leaning) * 40, y: 512 + sin(leaning) * 40)
    c.saveGState()
    circle(c, p, 214); c.clip()
    shade(c, colour(0.80, 0.90, 0.99), colour(0.33, 0.46, 0.68), from: CGPoint(x: p.x - 110, y: p.y + 214), to: CGPoint(x: p.x + 110, y: p.y - 214))
    c.restoreGState()
    // Hollowed, for a thumb.
    c.saveGState()
    circle(c, p, 150); c.clip()
    shade(c, colour(0.40, 0.53, 0.75), colour(0.70, 0.82, 0.95), from: CGPoint(x: p.x - 80, y: p.y + 150), to: CGPoint(x: p.x + 80, y: p.y - 150))
    c.restoreGState()
}
