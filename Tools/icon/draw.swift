// Draws the app icon's layers:  swiftc Tools/icon/draw.swift -o build/draw-icon && build/draw-icon
// With a folder, it makes a whole icon there as an .iconset too, for when actool can’t.
// (Apps/MacAmiga/Resources/AppIcon.icon/icon.json puts them together.)
import AppKit

let out = URL(fileURLWithPath: "Apps/MacAmiga/Resources/AppIcon.icon/Assets")
let size = 1024.0
var layers: [String: CGImage] = [:]
func layer(_ name: String, _ draw: (CGContext) -> Void) {
    let c = CGContext(data: nil, width: Int(size), height: Int(size), bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    draw(c)
    layers[name] = c.makeImage()!
    try! NSBitmapImageRep(cgImage: c.makeImage()!).representation(using: .png, properties: [:])!.write(to: out.appendingPathComponent(name + ".png"))
}
func colour(_ r: Double, _ g: Double, _ b: Double, _ a: Double = 1) -> CGColor { CGColor(srgbRed: r, green: g, blue: b, alpha: a) }
func box(_ c: CGContext, _ x: Double, _ y: Double, _ w: Double, _ h: Double, _ r: Double, _ k: CGColor) {
    c.addPath(CGPath(roundedRect: CGRect(x: x, y: y, width: w, height: h), cornerWidth: r, cornerHeight: r, transform: nil))
    c.setFillColor(k); c.fillPath()
}
func gradient(_ c: CGContext, _ x: Double, _ y: Double, _ w: Double, _ h: Double, _ r: Double, _ top: CGColor, _ bottom: CGColor) {
    c.saveGState()
    c.addPath(CGPath(roundedRect: CGRect(x: x, y: y, width: w, height: h), cornerWidth: r, cornerHeight: r, transform: nil)); c.clip()
    c.drawLinearGradient(CGGradient(colorsSpace: nil, colors: [top, bottom] as CFArray, locations: nil)!, start: CGPoint(x: 0, y: y + h), end: CGPoint(x: 0, y: y), options: [])
    c.restoreGState()
}

// A floppy disc: its case…
layer("disc") { c in
    let k = CGMutablePath()   // (with a corner cut off)
    let r = CGRect(x: 172, y: 162, width: 680, height: 700), a = 40.0, cut = 58.0
    k.move(to: CGPoint(x: r.minX + a, y: r.minY)); k.addLine(to: CGPoint(x: r.maxX - a, y: r.minY)); k.addQuadCurve(to: CGPoint(x: r.maxX, y: r.minY + a), control: CGPoint(x: r.maxX, y: r.minY))
    k.addLine(to: CGPoint(x: r.maxX, y: r.maxY - cut)); k.addLine(to: CGPoint(x: r.maxX - cut, y: r.maxY)); k.addLine(to: CGPoint(x: r.minX + a, y: r.maxY)); k.addQuadCurve(to: CGPoint(x: r.minX, y: r.maxY - a), control: CGPoint(x: r.minX, y: r.maxY))
    k.addLine(to: CGPoint(x: r.minX, y: r.minY + a)); k.addQuadCurve(to: CGPoint(x: r.minX + a, y: r.minY), control: CGPoint(x: r.minX, y: r.minY)); k.closeSubpath()
    c.saveGState(); c.addPath(k); c.clip()
    c.drawLinearGradient(CGGradient(colorsSpace: nil, colors: [colour(0.2, 0.36, 0.78), colour(0.07, 0.13, 0.4)] as CFArray, locations: nil)!, start: CGPoint(x: 0, y: r.maxY), end: CGPoint(x: 0, y: r.minY), options: [])
    c.restoreGState()
    box(c, 200, 190, 34, 34, 5, colour(0.03, 0.06, 0.2)); box(c, 790, 190, 34, 34, 5, colour(0.03, 0.06, 0.2))
}

// …its shutter, and a label with a rainbow on it.
layer("label") { c in
    gradient(c, 330, 606, 392, 256, 14, colour(0.93, 0.94, 0.96), colour(0.62, 0.64, 0.69))
    box(c, 580, 642, 88, 184, 8, colour(0.1, 0.14, 0.32))
    gradient(c, 240, 206, 544, 350, 22, colour(1, 1, 0.98), colour(0.9, 0.9, 0.87))
    let stripes = [(0.91, 0.18, 0.2), (0.97, 0.55, 0.12), (0.98, 0.84, 0.16), (0.24, 0.7, 0.32), (0.16, 0.46, 0.9), (0.5, 0.26, 0.78)]
    for (i, s) in stripes.enumerated() { box(c, 240, 496 - Double(i) * 27 - 27, 544, 27.5, 0, colour(s.0, s.1, s.2)) }
    for i in 0..<3 { box(c, 284, 286 - Double(i) * 26, 456 - Double(i) * 90, 9, 4, colour(0.62, 0.64, 0.7)) }
}

if CommandLine.arguments.count > 1 {
    let set = URL(fileURLWithPath: CommandLine.arguments[1])
    try! FileManager.default.createDirectory(at: set, withIntermediateDirectories: true)
    for (points, scale) in [(16, 1), (16, 2), (32, 1), (32, 2), (128, 1), (128, 2), (256, 1), (256, 2), (512, 1), (512, 2)] {
        let n = points * scale
        let c = CGContext(data: nil, width: n, height: n, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        c.interpolationQuality = .high
        c.scaleBy(x: Double(n) / size, y: Double(n) / size)
        // Apple's shape: 824 across, in the middle of 1024.
        let shape = CGPath(roundedRect: CGRect(x: 100, y: 100, width: 824, height: 824), cornerWidth: 186, cornerHeight: 186, transform: nil)
        c.saveGState()
        c.setShadow(offset: CGSize(width: 0, height: -10 * Double(n) / size), blur: 24 * Double(n) / size, color: colour(0, 0, 0, 0.35))
        c.addPath(shape); c.setFillColor(colour(0.8, 0.79, 0.76)); c.fillPath()
        c.restoreGState()
        c.saveGState()
        c.addPath(shape); c.clip()
        gradient(c, 100, 100, 824, 824, 0, colour(0.93, 0.92, 0.88), colour(0.7, 0.69, 0.66))
        c.setShadow(offset: CGSize(width: 0, height: -8 * Double(n) / size), blur: 20 * Double(n) / size, color: colour(0, 0, 0, 0.5))
        for l in ["disc", "label"] { c.draw(layers[l]!, in: CGRect(x: 100, y: 100, width: 824, height: 824)) }
        c.restoreGState()
        try! NSBitmapImageRep(cgImage: c.makeImage()!).representation(using: .png, properties: [:])!
            .write(to: set.appendingPathComponent("icon_\(points)x\(points)\(scale == 2 ? "@2x" : "").png"))
    }
}
