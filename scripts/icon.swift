import AppKit

func rgb(_ r: Int, _ g: Int, _ b: Int) -> NSColor {
    NSColor(srgbRed: CGFloat(r)/255, green: CGFloat(g)/255, blue: CGFloat(b)/255, alpha: 1)
}
func render(_ size: Int, _ path: String) throws {
    let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size, bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
    let scale = CGFloat(size) / 1024
    let matrix = NSAffineTransform()
    matrix.scale(by: scale)
    matrix.concat()
    let tile = NSBezierPath(roundedRect: NSRect(x: 94,y: 94,width: 836,height: 836), xRadius: 190,yRadius: 190)
    NSGradient(starting: rgb(19,20,28),ending: rgb(58,61,76))!.draw(in: tile, angle: 84)
    rgb(69,71,84).setStroke()
    tile.lineWidth = 6
    tile.stroke()
    func arrow(_ x: CGFloat, _ a: NSColor, _ b: NSColor) {
        let chevron = NSBezierPath()
        chevron.move(to: NSPoint(x: x, y: 746))
        for (dx, y) in [(132, 746), (286, 512), (132, 278), (0, 278), (154, 512)] {
            chevron.line(to: NSPoint(x: x + CGFloat(dx), y: CGFloat(y)))
        }
        chevron.close()
        NSGradient(starting: a, ending: b)!.draw(in: chevron, angle: 70)
    }
    arrow(252, rgb(27, 101, 237), rgb(65, 157, 255))
    arrow(486, rgb(55, 148, 255), rgb(127, 207, 255))
    NSGraphicsContext.restoreGraphicsState()
    try bitmap.representation(using:.png,properties:[:])!.write(to:URL(fileURLWithPath:path))
}
for i in [16,32,128,256,512] {
    for m in [1,2] {
        let suffix = m == 1 ? "" : "@2x"
        try render(i*m, "target/Xplayer.iconset/icon_\(i)x\(i)\(suffix).png")
    }
}
