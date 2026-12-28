// Cuts the drawn pictures into the shape of a macOS icon: shape <folder with large.png and small.png> <iconset>
import AppKit
import SwiftUI

let input = URL(fileURLWithPath: CommandLine.arguments[1]), output = URL(fileURLWithPath: CommandLine.arguments[2])
let space = CGColorSpace(name: CGColorSpace.sRGB)!

func picture(_ name: String) -> CGImage {
    let source = CGImageSourceCreateWithURL(input.appendingPathComponent("\(name).png") as CFURL, nil)!
    return CGImageSourceCreateImageAtIndex(source, 0, nil)!
}

let large = picture("large"), small = picture("small")

func icon(_ pixels: Int) -> CGImage {
    let context = CGContext(
        data: nil, width: pixels, height: pixels, bitsPerComponent: 8, bytesPerRow: 0, space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
    )!
    context.interpolationQuality = .high
    // Apple's grid: 824 of 1024 with a corner of 185. The two smallest use a little more of their room.
    let side = Double(pixels) * (pixels <= 32 ? 0.875 : 824.0 / 1024), inset = (Double(pixels) - side) / 2
    let box = CGRect(x: inset, y: inset, width: side, height: side)
    let shape = RoundedRectangle(cornerRadius: side * 0.225, style: .continuous).path(in: box).cgPath
    let unit = side / 824

    context.saveGState()
    context.setShadow(offset: CGSize(width: 0, height: -10 * unit), blur: 22 * unit, color: CGColor(gray: 0, alpha: 0.32))
    context.addPath(shape)
    context.setFillColor(CGColor(srgbRed: 0.02, green: 0.04, blue: 0.12, alpha: 1))
    context.fillPath()
    context.restoreGState()

    context.addPath(shape)
    context.clip()
    context.draw(pixels <= 32 ? small : large, in: box)
    if pixels > 32 {
        // Light on the upper edge, as on a pane of glass.
        let edge = [CGColor(gray: 1, alpha: 0.5), CGColor(gray: 1, alpha: 0.08), CGColor(gray: 1, alpha: 0.2)] as CFArray
        context.addPath(shape.copy(strokingWithWidth: 6 * unit, lineCap: .round, lineJoin: .round, miterLimit: 1))
        context.clip()
        context.drawLinearGradient(
            CGGradient(colorsSpace: space, colors: edge, locations: [0, 0.5, 1])!, start: CGPoint(x: 0, y: box.maxY), end: CGPoint(x: 0, y: box.minY), options: []
        )
    }
    return context.makeImage()!
}

for points in [16, 32, 128, 256, 512] {
    for scale in [1, 2] {
        let name = "icon_\(points)x\(points)\(scale == 2 ? "@2x" : "").png"
        let file = CGImageDestinationCreateWithURL(output.appendingPathComponent(name) as CFURL, "public.png" as CFString, 1, nil)!
        CGImageDestinationAddImage(file, icon(points * scale), nil)
        guard CGImageDestinationFinalize(file) else { fatalError("\(name) wasn't written") }
    }
}
