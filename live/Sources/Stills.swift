import AVFoundation
import CoreVideo
import ImageIO
import VideoToolbox

struct PictureError: Error, CustomStringConvertible {
    let description: String
}

enum Stills {
    /// The picture as a buffer other processes can show, just big enough to fill `pixels`.
    static func load(_ path: String, filling pixels: CGSize) throws -> CVPixelBuffer {
        // Read first, so the file may go while it is decoded.
        let data = try Data(contentsOf: URL(fileURLWithPath: path))
        guard let source = CGImageSourceCreateWithData(data as CFData, [kCGImageSourceShouldCache: false] as CFDictionary),
            let image = CGImageSourceCreateImageAtIndex(source, 0, [kCGImageSourceShouldCacheImmediately: false] as CFDictionary)
        else { throw PictureError(description: "not a picture, \(data.count) bytes") }
        let size = CGSize(width: image.width, height: image.height)
        let fill = max(pixels.width / size.width, pixels.height / size.height)
        // Up to a few pixels more than needed the picture stays as it was drawn.
        let scale = fill < 0.97 ? fill : 1
        return try draw(image, width: max(1, Int((size.width * scale).rounded())), height: max(1, Int((size.height * scale).rounded())))
    }

    static func draw(_ image: CGImage, width: Int, height: Int) throws -> CVPixelBuffer {
        let own = image.colorSpace.flatMap { $0.model == .rgb && $0.supportsOutput && !$0.isHDR() ? $0 : nil }
        let space = own ?? CGColorSpace(name: CGColorSpace.sRGB)!
        let buffer = try buffer(width: width, height: height, space: space)
        CVPixelBufferLockBaseAddress(buffer, [])
        defer { CVPixelBufferUnlockBaseAddress(buffer, []) }
        guard
            let context = CGContext(
                data: CVPixelBufferGetBaseAddress(buffer), width: width, height: height, bitsPerComponent: 8,
                bytesPerRow: CVPixelBufferGetBytesPerRow(buffer), space: space,
                bitmapInfo: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
            )
        else { throw PictureError(description: "no context for \(width)x\(height)") }
        context.interpolationQuality = .high
        context.setBlendMode(.copy)
        context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
        return buffer
    }

    static func buffer(width: Int, height: Int, space: CGColorSpace) throws -> CVPixelBuffer {
        var made: CVPixelBuffer?
        let status = CVPixelBufferCreate(
            nil, width, height, kCVPixelFormatType_32BGRA,
            [
                kCVPixelBufferIOSurfacePropertiesKey: [:] as CFDictionary,
                kCVPixelBufferCGBitmapContextCompatibilityKey: true,
            ] as CFDictionary, &made)
        guard let made else { throw PictureError(description: "no buffer for \(width)x\(height), \(status)") }
        CVBufferSetAttachment(made, kCVImageBufferCGColorSpaceKey, space, .shouldPropagate)
        if let surface = CVPixelBufferGetIOSurface(made)?.takeUnretainedValue(), let list = space.copyPropertyList() {
            IOSurfaceSetValue(surface, kIOSurfaceColorSpace, list)
        }
        return made
    }

    static func sample(_ buffer: CVPixelBuffer) throws -> CMSampleBuffer {
        let format = try CMVideoFormatDescription(imageBuffer: buffer)
        let timing = CMSampleTimingInfo(duration: .invalid, presentationTimeStamp: .zero, decodeTimeStamp: .invalid)
        let sample = try CMSampleBuffer(imageBuffer: buffer, formatDescription: format, sampleTiming: timing)
        sample.markDisplayImmediately()
        return sample
    }

    /// The colour a surface shows should its video ever be missing: never black.
    static func average(_ buffer: CVPixelBuffer) -> CGColor? {
        CVPixelBufferLockBaseAddress(buffer, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(buffer, .readOnly) }
        guard let base = CVPixelBufferGetBaseAddress(buffer)?.assumingMemoryBound(to: UInt8.self) else { return nil }
        let (width, height, row) = (CVPixelBufferGetWidth(buffer), CVPixelBufferGetHeight(buffer), CVPixelBufferGetBytesPerRow(buffer))
        var sum = (0, 0, 0)
        for y in 0..<16 {
            for x in 0..<16 {
                let pixel = base + (height * (2 * y + 1) / 32) * row + (width * (2 * x + 1) / 32) * 4
                sum = (sum.0 + Int(pixel[2]), sum.1 + Int(pixel[1]), sum.2 + Int(pixel[0]))
            }
        }
        let share = { (part: Int) in CGFloat(part) / 256 / 255 }
        return CGColor(srgbRed: share(sum.0), green: share(sum.1), blue: share(sum.2), alpha: 1)
    }
}

extension CMSampleBuffer {
    /// Without this a frame waits for its time on a clock that stands still, and the layer stays empty.
    func markDisplayImmediately() {
        guard let list = CMSampleBufferGetSampleAttachmentsArray(self, createIfNecessary: true), CFArrayGetCount(list) > 0 else { return }
        let first = unsafeBitCast(CFArrayGetValueAtIndex(list, 0), to: CFMutableDictionary.self)
        CFDictionarySetValue(
            first, Unmanaged.passUnretained(kCMSampleAttachmentKey_DisplayImmediately).toOpaque(),
            Unmanaged.passUnretained(kCFBooleanTrue).toOpaque()
        )
    }

    var isPreroll: Bool {
        let list = CMSampleBufferGetSampleAttachmentsArray(self, createIfNecessary: false) as? [[CFString: Any]]
        return list?.first?[kCMSampleAttachmentKey_DoNotDisplay] as? Bool == true
    }
}
