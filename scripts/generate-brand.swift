import AppKit

let args = CommandLine.arguments
guard args.count == 3, let artwork = NSImage(contentsOfFile: args[1]) else {
    fatalError("usage: swift generate-brand.swift VECTOR.svg OUTPUT_DIRECTORY")
}
let folder = URL(fileURLWithPath: args[2])
try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)

func png(_ size: Int) -> Data {
    let image = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size,
        bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
        bitmapFormat: [], bytesPerRow: 0, bitsPerPixel: 0)!
    image.size = NSSize(width: size, height: size)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: image)
    artwork.draw(in: NSRect(x: 0, y: 0, width: size, height: size))
    NSGraphicsContext.restoreGraphicsState()
    return image.representation(using: .png, properties: [:])!
}
func bigEndian(_ value: Int) -> [UInt8] {
    (0..<4).reversed().map { UInt8(truncatingIfNeeded: value >> (8 * $0)) }
}
var entries = Data()
for (tag, size) in [("icp4", 16), ("icp5", 32), ("icp6", 64), ("ic07", 128),
    ("ic08", 256), ("ic09", 512), ("ic10", 1024)] {
    let frame = png(size)
    entries.append(contentsOf: tag.utf8)
    entries.append(contentsOf: bigEndian(8 + frame.count))
    entries.append(frame)
}
var icns = Data("icns".utf8)
icns.append(contentsOf: bigEndian(8 + entries.count))
icns.append(entries)
try icns.write(to: folder.appendingPathComponent("ffcrate.icns"))
let sizes = [16, 24, 32, 48, 64, 128, 256]
let frames = sizes.map(png)
var ico = Data([0, 0, 1, 0, UInt8(sizes.count), 0])
func append32(_ value: Int) {
    ico.append(contentsOf: (0..<4).map { UInt8(truncatingIfNeeded: value >> (8 * $0)) })
}
var offset = 6 + sizes.count * 16
for (size, frame) in zip(sizes, frames) {
    let unit = UInt8(truncatingIfNeeded: size)
    ico.append(contentsOf: [unit, unit, 0, 0, 1, 0, 32, 0])
    append32(frame.count)
    append32(offset)
    offset += frame.count
}
frames.forEach { ico.append($0) }
try ico.write(to: folder.appendingPathComponent("ffcrate.ico"))
for size in [44, 50, 64, 150, 192, 512] {
    try png(size).write(to: folder.appendingPathComponent("ffcrate-\(size).png"))
}
