// The icons of the volume. A Finder that shows hidden files shows them in the window too, so they belong in its picture.
//   icons volume <AppIcon.iconset> <folder.iconset>    Freshcoat's icon up to the largest a desktop has, nothing at the window's size
//   icons empty <folder>                               gives a folder an icon that can't be seen
import AppKit

func icon(_ pixels: Int) -> NSBitmapImageRep {
    NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
        colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0
    )!
}

let words = CommandLine.arguments
switch words[1] {
case "volume":
    let from = URL(fileURLWithPath: words[2]), to = URL(fileURLWithPath: words[3]), files = FileManager.default
    for points in [16, 32, 128, 256, 512] {
        for scale in [1, 2] {
            let name = "icon_\(points)x\(points)\(scale == 2 ? "@2x" : "").png", pixels = points * scale
            let file = to.appendingPathComponent(name)
            if pixels <= 256 {
                try files.copyItem(at: from.appendingPathComponent(name), to: file)
            } else {
                try icon(pixels).representation(using: .png, properties: [:])!.write(to: file)
            }
        }
    }
default:
    let image = NSImage(size: NSSize(width: 512, height: 512))
    image.addRepresentation(icon(512))
    guard NSWorkspace.shared.setIcon(image, forFile: words[2]) else { fatalError("\(words[2]) got no icon") }
}
