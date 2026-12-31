import AppKit

// Finder uses logical points for the icon positions in dmg.py.
let size = NSSize(width: 568, height: 330)
let output = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
for scale in [1, 2] {
    let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 568 * scale,
        pixelsHigh: 330 * scale, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true,
        isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
    let transform = NSAffineTransform()
    transform.scale(by: CGFloat(scale))
    transform.concat()
    let ink = NSColor(srgbRed: 0.09, green: 0.14, blue: 0.23, alpha: 1)
    let sky = NSColor(srgbRed: 0.90, green: 0.95, blue: 1.0, alpha: 1)
    NSGradient(starting: sky, ending: .white)!.draw(in: NSRect(origin: .zero, size: size), angle: 90)
    func centered(_ label: String, y: CGFloat, font: NSFont, color: NSColor) {
        let text = NSAttributedString(string: label, attributes: [.font: font, .foregroundColor: color])
        text.draw(at: NSPoint(x: (size.width - text.size().width) / 2, y: y))
    }
    centered("安装 Xplayer", y: 258, font: .systemFont(ofSize: 24, weight: .semibold), color: ink)
    centered("将 Xplayer 拖到右侧的「应用程序」文件夹", y: 32,
             font: .systemFont(ofSize: 14), color: ink.withAlphaComponent(0.76))
    for i in 0..<3 {
        let x = CGFloat(263 + i * 16)
        let arrow = NSBezierPath()
        arrow.move(to: NSPoint(x: x, y: 183))
        arrow.line(to: NSPoint(x: x + 10, y: 172))
        arrow.line(to: NSPoint(x: x, y: 161))
        arrow.lineWidth = 5
        arrow.lineJoinStyle = .round
        arrow.lineCapStyle = .round
        NSColor(srgbRed: 0.11, green: 0.5, blue: 0.98, alpha: 0.3 + CGFloat(i) * 0.35).setStroke()
        arrow.stroke()
    }
    NSGraphicsContext.restoreGraphicsState()
    let file = scale == 1 ? "install.png" : "install@2x.png"
    try bitmap.representation(using: .png, properties: [:])!.write(to: output.appendingPathComponent(file))
}
