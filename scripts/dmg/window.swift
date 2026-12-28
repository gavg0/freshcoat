// Puts the picture behind the installer's window together: window <paint.heic> <picture.jpg>
// The numbers are points in the window, from its top left. The icons' places are in window.py too.
import AppKit
import CoreImage

let output = URL(fileURLWithPath: CommandLine.arguments[2])
let space = CGColorSpace(name: CGColorSpace.sRGB)!
// The window shows 760 × 540 of it. The rest is there for whoever pulls it larger.
let room = CGSize(width: 1500, height: 1120), half = 560.0, scale = 2.0
let app = CGPoint(x: 150, y: 274), folder = CGPoint(x: 584, y: 274)

func color(_ code: UInt32, _ alpha: Double = 1) -> CGColor {
    CGColor(srgbRed: Double(code >> 16 & 255) / 255, green: Double(code >> 8 & 255) / 255, blue: Double(code & 255) / 255, alpha: alpha)
}

let cream: UInt32 = 0xEDE6DB
let context = CGContext(
    data: nil, width: Int(room.width * scale), height: Int(room.height * scale), bitsPerComponent: 8, bytesPerRow: 0, space: space,
    bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue
)!
context.interpolationQuality = .high
context.scaleBy(x: scale, y: scale)
context.translateBy(x: 0, y: room.height)
context.scaleBy(x: 1, y: -1)

// The part of the paint where one stroke runs from the app to the folder, and under it the same again upside down.
let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: CommandLine.arguments[1]) as CFURL, nil)!
let paint = CGImageSourceCreateImageAtIndex(source, 0, nil)!
let from = CGPoint(x: 843, y: 323), all = CGSize(width: Double(paint.width) / scale, height: Double(paint.height) / scale)
let part = paint.cropping(to: CGRect(x: from.x * scale, y: from.y * scale, width: room.width * scale, height: half * scale))!
guard from.x + room.width <= all.width, from.y + half <= all.height else { fatalError("The paint is too small") }
let upper = CGRect(x: 0, y: 0, width: room.width, height: half)
context.draw(part, in: upper.offsetBy(dx: 0, dy: half))
context.translateBy(x: 0, y: half)
context.scaleBy(x: 1, y: -1)
context.draw(part, in: upper)
context.scaleBy(x: 1, y: -1)
context.translateBy(x: 0, y: -half)

func blurred(_ sigma: Double) -> CGImage {
    let sharp = CIImage(cgImage: context.makeImage()!)
    return CIContext(options: [.workingColorSpace: space]).createCGImage(
        sharp.clampedToExtent().applyingGaussianBlur(sigma: sigma * scale), from: sharp.extent, format: .RGBA8, colorSpace: space
    )!
}
func drawUpright(_ image: CGImage) {
    context.saveGState()
    context.translateBy(x: 0, y: room.height)
    context.scaleBy(x: 1, y: -1)
    context.draw(image, in: CGRect(origin: .zero, size: room))
    context.restoreGState()
}

// Finder writes the names in black, or in white on a Mac in dark mode. Between the two there is one light that carries both,
// and the grain is out of the way there.
let names = [("Freshcoat", app, 96.0, 0x4A70FF as UInt32, 1.0), ("Applications", folder, 118.0, 0x3C62F4, 1.0)]
let calm = blurred(9)
for (_, at, width, tone, share) in names {
    let soft = CGContext(
        data: nil, width: Int(room.width), height: Int(room.height), bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceGray(),
        bitmapInfo: CGImageAlphaInfo.none.rawValue
    )!
    let box = CGRect(x: at.x - width / 2, y: at.y + 75, width: width, height: 22)
    soft.setFillColor(gray: 1, alpha: 1)
    // The mask is drawn into the turned room, so it is upside down as well.
    soft.addPath(CGPath(roundedRect: box, cornerWidth: 11, cornerHeight: 11, transform: nil))
    soft.fillPath()
    let mask = CIContext().createCGImage(
        CIImage(cgImage: soft.makeImage()!).clampedToExtent().applyingGaussianBlur(sigma: 8), from: CGRect(origin: .zero, size: room),
        format: .L8, colorSpace: CGColorSpaceCreateDeviceGray()
    )!
    context.saveGState()
    context.clip(to: CGRect(origin: .zero, size: room), mask: mask)
    drawUpright(calm)
    context.setFillColor(color(tone, share))
    context.fill(box.insetBy(dx: -40, dy: -40))
    context.restoreGState()
}

// Words.
let fonts = "crates/ui/assets/fonts/"
func font(_ file: String, _ size: Double, _ axes: [(String, Double)]) -> CTFont {
    let all = CTFontManagerCreateFontDescriptorsFromURL(URL(fileURLWithPath: fonts + file) as CFURL) as! [CTFontDescriptor]
    let values = Dictionary(uniqueKeysWithValues: axes.map { name, value in
        (NSNumber(value: name.utf8.reduce(UInt32(0)) { $0 << 8 | UInt32($1) }), NSNumber(value: value))
    })
    return CTFontCreateWithFontDescriptor(CTFontDescriptorCreateCopyWithAttributes(all[0], [kCTFontVariationAttribute: values] as CFDictionary), size, nil)
}
@discardableResult
func write(_ text: String, _ font: CTFont, at place: CGPoint, _ color: CGColor, spacing: Double = 0) -> Double {
    let line = CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: [
        .init(kCTFontAttributeName as String): font, .init(kCTForegroundColorAttributeName as String): color, .kern: spacing,
    ]))
    context.saveGState()
    context.translateBy(x: place.x, y: place.y)
    context.scaleBy(x: 1, y: -1)
    context.textPosition = .zero
    CTLineDraw(line, context)
    context.restoreGState()
    return CTLineGetTypographicBounds(line, nil, nil, nil)
}
func plex(_ size: Double, _ weight: Double) -> CTFont { font("IBMPlexSans-Variable.ttf", size, [("wght", weight)]) }

write("Freshcoat", font("Anybody-Variable.ttf", 74, [("wght", 900), ("wdth", 118)]), at: CGPoint(x: 33, y: 92), color(cream))
write("Drag it across.", plex(16, 400), at: CGPoint(x: 36, y: 138), color(cream))

// What macOS asks once, on the dark glass the introduction has too.
let panel = CGRect(x: 20, y: 412, width: 720, height: 80)
let glass = CGPath(roundedRect: panel, cornerWidth: 16, cornerHeight: 16, transform: nil)
context.saveGState()
context.addPath(glass)
context.clip()
drawUpright(blurred(22))
context.restoreGState()
context.addPath(glass)
context.setFillColor(color(0x0A0C16, 0.74))
context.fillPath()
context.addPath(CGPath(roundedRect: panel.insetBy(dx: 0.5, dy: 0.5), cornerWidth: 15.5, cornerHeight: 15.5, transform: nil))
context.setStrokeColor(CGColor(gray: 1, alpha: 0.13))
context.setLineWidth(1)
context.strokePath()

let notes = [
    ("Open Freshcoat", "macOS stops it once. Click Done."),
    ("Open System Settings", "Privacy & Security, at the bottom."),
    ("Click Open Anyway", "From then on it just opens."),
]
let columns = [40.0, 284.0, 526.0]
let mono = font("IBMPlexMono-Medium.ttf", 12, [])
for (number, note) in notes.enumerated() {
    let x = columns[number]
    let circle = CGRect(x: x, y: panel.minY + 18, width: 22, height: 22)
    context.setStrokeColor(color(cream, 0.5))
    context.setLineWidth(1)
    context.strokeEllipse(in: circle)
    write("\(number + 1)", mono, at: CGPoint(x: circle.midX - 3.6, y: circle.midY + 4.2), color(cream))
    write(note.0, plex(14, 600), at: CGPoint(x: x + 32, y: panel.minY + 34), color(cream))
    write(note.1, plex(12.5, 400), at: CGPoint(x: x + 32, y: panel.minY + 54), color(cream, 0.72))
}

let file = CGImageDestinationCreateWithURL(output as CFURL, (output.pathExtension == "png" ? "public.png" : "public.jpeg") as CFString, 1, nil)!
CGImageDestinationAddImage(file, context.makeImage()!, [
    kCGImagePropertyDPIWidth: 72 * scale, kCGImagePropertyDPIHeight: 72 * scale, kCGImageDestinationLossyCompressionQuality: 0.8,
] as CFDictionary)
guard CGImageDestinationFinalize(file) else { fatalError("\(output.path) wasn't written") }

/// How light it is behind the names. 0.18 is as far from black as from white.
func light(_ box: CGRect) -> Double {
    let data = context.data!.assumingMemoryBound(to: UInt8.self)
    var sum = 0.0, count = 0.0
    for y in Int(box.minY * scale)..<Int(box.maxY * scale) {
        for x in Int(box.minX * scale)..<Int(box.maxX * scale) {
            let at = y * context.bytesPerRow + x * 4
            let part = (0..<3).map { i in
                let v = Double(data[at + i]) / 255
                return v <= 0.04045 ? v / 12.92 : pow((v + 0.055) / 1.055, 2.4)
            }
            sum += 0.2126 * part[0] + 0.7152 * part[1] + 0.0722 * part[2]
            count += 1
        }
    }
    return sum / count
}
for (name, at, width, _, _) in names {
    print(name, "stands on", String(format: "%.3f", light(CGRect(x: at.x - width / 2 + 8, y: at.y + 77, width: width - 16, height: 18))))
}
