#!/usr/bin/env swift

import AppKit

let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
let sourcePath = root.appendingPathComponent("examples/counter.rs")
let source = try String(contentsOf: sourcePath, encoding: .utf8)
let sample = source.components(separatedBy: "\n\nfn main()")[0]
let lines = sample.components(separatedBy: "\n")
let output = root.appendingPathComponent("assets/readme/counter.png")

func color(_ rgb: UInt32) -> NSColor {
    NSColor(srgbRed: CGFloat((rgb >> 16) & 255) / 255,
            green: CGFloat((rgb >> 8) & 255) / 255,
            blue: CGFloat(rgb & 255) / 255, alpha: 1)
}

func paint(_ text: String, at: CGPoint, font: NSFont, ink: NSColor) {
    (text as NSString).draw(at: at, withAttributes: [.font: font, .foregroundColor: ink])
}

let width = 952
let lineHeight: CGFloat = 23
let height = 123 + Int(lineHeight) * lines.count
let scale = 2
let pixels = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: width * scale,
    pixelsHigh: height * scale, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
    colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
let context = NSGraphicsContext(bitmapImageRep: pixels)!
let cg = context.cgContext
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = context
cg.scaleBy(x: CGFloat(scale), y: CGFloat(scale))

let bounds = CGRect(x: 0, y: 0, width: width, height: height)
let backing = NSBezierPath(roundedRect: bounds, xRadius: 22, yRadius: 22)
NSGradient(starting: color(0x304b62), ending: color(0x151e2c))!
    .draw(in: backing, angle: -54)

let panel = bounds.insetBy(dx: 24, dy: 24)
let shadow = NSShadow()
shadow.shadowOffset = CGSize(width: 0, height: -5)
shadow.shadowBlurRadius = 16
shadow.shadowColor = NSColor.black.withAlphaComponent(0.30)
cg.saveGState()
shadow.set()
let window = NSBezierPath(roundedRect: panel, xRadius: 13, yRadius: 13)
color(0x101823).setFill()
window.fill()
cg.restoreGState()
color(0x51677d).setStroke()
window.lineWidth = 1
window.stroke()

let barY = panel.maxY - 38
let divider = CGRect(x: panel.minX, y: barY, width: panel.width, height: 1)
color(0x263548).setFill()
divider.fill()
for (index, dot) in [0xf08b85, 0xefbc70, 0x8fc4b2].enumerated() {
    color(UInt32(dot)).setFill()
    NSBezierPath(ovalIn: CGRect(x: panel.minX + 17 + CGFloat(index) * 15,
                               y: barY + 14, width: 8, height: 8)).fill()
}
let filenameFont = NSFont.systemFont(ofSize: 13, weight: .semibold)
let filename = "counter.rs"
let titleWidth = (filename as NSString).size(withAttributes: [.font: filenameFont]).width
paint(filename, at: CGPoint(x: bounds.midX - titleWidth / 2, y: barY + 10),
      font: filenameFont, ink: color(0xcbd8e7))
paint("Rust", at: CGPoint(x: panel.maxX - 44, y: barY + 10),
      font: .systemFont(ofSize: 12, weight: .medium), ink: color(0x93a7bf))

let codeFont = NSFont.monospacedSystemFont(ofSize: 15, weight: .regular)
let numberFont = NSFont.monospacedSystemFont(ofSize: 12, weight: .regular)
let advance = ("M" as NSString).size(withAttributes: [.font: codeFont]).width
let tokens = try NSRegularExpression(
    pattern: #"//.*$|"[^"\\]*(?:\\.[^"\\]*)*"|#\[[^\]]*\]|</?[A-Z][A-Za-z]*|\b(?:use|let|fn|mut)\b|\b[0-9][A-Za-z0-9_]*\b|\b[A-Za-z_]\w*(?=[!(])|\b[A-Z][A-Za-z0-9_]*\b"#)
let plain = color(0xe4ecf7)
for (index, line) in lines.enumerated() {
    let y = barY - 33 - CGFloat(index) * lineHeight
    let start = panel.minX + 54
    paint(String(format: "%2d", index + 1), at: CGPoint(x: panel.minX + 15, y: y + 1),
          font: numberFont, ink: color(0x8399b3))
    let code = line as NSString
    var cursor = 0
    for match in tokens.matches(in: line, range: NSRange(location: 0, length: code.length)) {
        let token = code.substring(with: match.range)
        let prefix = code.substring(with: NSRange(location: cursor, length: match.range.location - cursor))
        paint(prefix, at: CGPoint(x: start + CGFloat(cursor) * advance, y: y), font: codeFont, ink: plain)
        let ink: NSColor
        if token.hasPrefix("\"") {
            ink = color(0xa8d5b6)
        } else if token.hasPrefix("<") || token.first?.isUppercase == true {
            ink = color(0x98d3e3)
        } else if token.hasPrefix("#") || ["use", "let", "fn", "mut"].contains(token) {
            ink = color(0xc5b3f5)
        } else if token.hasPrefix("//") {
            ink = color(0x93a7bf)
        } else if token.first?.isNumber == true {
            ink = color(0xf3c09f)
        } else {
            ink = color(0xadcaf4)
        }
        paint(token, at: CGPoint(x: start + CGFloat(match.range.location) * advance, y: y),
              font: codeFont, ink: ink)
        cursor = NSMaxRange(match.range)
    }
    let tail = code.substring(from: cursor)
    paint(tail, at: CGPoint(x: start + CGFloat(cursor) * advance, y: y), font: codeFont, ink: plain)
}
NSGraphicsContext.restoreGraphicsState()
try FileManager.default.createDirectory(at: output.deletingLastPathComponent(),
    withIntermediateDirectories: true)
try pixels.representation(using: .png, properties: [:])!.write(to: output, options: .atomic)
