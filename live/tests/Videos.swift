import AVFoundation
import CoreGraphics
import ImageIO
import VideoToolbox

/// Stills and loops made for the tests: HEVC Main10 with an sRGB transfer, the first frame equal to the still.
/// A white bar walks from left to right once per turn, so a picture of the window says which frame is up.
enum Videos {
    static let folder: URL = Places.documents.deletingLastPathComponent().appendingPathComponent("media")
    static let rate: Int32 = 30

    static func still(_ name: String, in folder: URL, seed: Int, size: CGSize) throws -> String {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let file = folder.appendingPathComponent("\(name).png")
        let context = context(size)
        draw(seed: seed, share: 0, in: context, size)
        guard let image = context.makeImage(), let target = CGImageDestinationCreateWithURL(file as CFURL, "public.png" as CFString, 1, nil)
        else {
            throw PictureError(description: "no still")
        }
        CGImageDestinationAddImage(target, image, nil)
        guard CGImageDestinationFinalize(target) else { throw PictureError(description: "no still written") }
        return file.path
    }

    static func loop(_ name: String, in folder: URL, seed: Int, size: CGSize, frames: Int) throws -> String {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let file = folder.appendingPathComponent("\(name).mov")
        try? FileManager.default.removeItem(at: file)
        let writer = try AVAssetWriter(outputURL: file, fileType: .mov)
        writer.shouldOptimizeForNetworkUse = true
        let tags = [
            AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_709_2,
            AVVideoTransferFunctionKey: kCVImageBufferTransferFunction_sRGB as String,
            AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_709_2,
        ]
        let input = AVAssetWriterInput(
            mediaType: .video,
            outputSettings: [
                AVVideoCodecKey: AVVideoCodecType.hevc, AVVideoWidthKey: Int(size.width), AVVideoHeightKey: Int(size.height),
                AVVideoColorPropertiesKey: tags,
                AVVideoCompressionPropertiesKey: [
                    AVVideoProfileLevelKey: kVTProfileLevel_HEVC_Main10_AutoLevel as String, AVVideoMaxKeyFrameIntervalKey: Int(rate),
                    AVVideoAverageBitRateKey: Int(size.width * size.height * 12),
                ] as [String: Any],
            ])
        input.expectsMediaDataInRealTime = false
        input.mediaTimeScale = 600
        let adaptor = AVAssetWriterInputPixelBufferAdaptor(
            assetWriterInput: input,
            sourcePixelBufferAttributes: [
                kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA, kCVPixelBufferWidthKey as String: Int(size.width),
                kCVPixelBufferHeightKey as String: Int(size.height), kCVPixelBufferIOSurfacePropertiesKey as String: [:] as [String: Any],
            ])
        writer.add(input)
        guard writer.startWriting() else { throw writer.error ?? PictureError(description: "the writer doesn't start") }
        writer.startSession(atSourceTime: .zero)
        for frame in 0..<frames {
            while !input.isReadyForMoreMediaData { usleep(500) }
            guard writer.status == .writing, let pool = adaptor.pixelBufferPool else {
                throw writer.error ?? PictureError(description: "the writer stopped")
            }
            var buffer: CVPixelBuffer?
            CVPixelBufferPoolCreatePixelBuffer(nil, pool, &buffer)
            guard let buffer else { throw PictureError(description: "no buffer") }
            CVPixelBufferLockBaseAddress(buffer, [])
            let context = CGContext(
                data: CVPixelBufferGetBaseAddress(buffer), width: Int(size.width), height: Int(size.height), bitsPerComponent: 8,
                bytesPerRow: CVPixelBufferGetBytesPerRow(buffer), space: CGColorSpace(name: CGColorSpace.sRGB)!,
                bitmapInfo: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
            )!
            draw(seed: seed, share: Double(frame) / Double(frames), in: context, size)
            CVPixelBufferUnlockBaseAddress(buffer, [])
            for (key, tag) in [
                (kCVImageBufferColorPrimariesKey, kCVImageBufferColorPrimaries_ITU_R_709_2),
                (kCVImageBufferTransferFunctionKey, kCVImageBufferTransferFunction_sRGB),
                (kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2),
            ] { CVBufferSetAttachment(buffer, key, tag, .shouldPropagate) }
            guard adaptor.append(buffer, withPresentationTime: CMTime(value: CMTimeValue(frame), timescale: rate)) else {
                throw writer.error ?? PictureError(description: "frame \(frame) refused")
            }
        }
        input.markAsFinished()
        writer.endSession(atSourceTime: CMTime(value: CMTimeValue(frames), timescale: rate))
        var done = false
        writer.finishWriting { DispatchQueue.main.async { done = true } }
        wait(60) { done }
        guard writer.status == .completed else { throw writer.error ?? PictureError(description: "not finished") }
        return file.path
    }

    private static func context(_ size: CGSize) -> CGContext {
        CGContext(
            data: nil, width: Int(size.width), height: Int(size.height), bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpace(name: CGColorSpace.sRGB)!,
            bitmapInfo: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
        )!
    }

    /// Four tones side by side below, a gradient in the middle, and above it the bar on black-free ground.
    static func draw(seed: Int, share: Double, in context: CGContext, _ size: CGSize) {
        let base = [(0.85, 0.35, 0.2), (0.15, 0.45, 0.8), (0.3, 0.7, 0.35)][seed % 3]
        let tone = { (light: Double) in CGColor(srgbRed: base.0 * light, green: base.1 * light, blue: base.2 * light, alpha: 1) }
        let gradient = CGGradient(
            colorsSpace: CGColorSpace(name: CGColorSpace.sRGB)!, colors: [tone(0.35), tone(1)] as CFArray, locations: [0, 1])!
        context.drawLinearGradient(gradient, start: .zero, end: CGPoint(x: size.width, y: 0), options: [])
        for index in 0..<4 {
            context.setFillColor(tone([0.25, 0.5, 0.75, 1][index]))
            context.fill(CGRect(x: size.width * Double(index) / 4, y: 0, width: size.width / 4, height: size.height * 0.3))
        }
        context.setFillColor(CGColor(srgbRed: base.0 * 0.4, green: base.1 * 0.4, blue: base.2 * 0.4, alpha: 1))
        context.fill(CGRect(x: 0, y: size.height * 0.7, width: size.width, height: size.height * 0.3))
        context.setFillColor(CGColor(srgbRed: 1, green: 1, blue: 1, alpha: 1))
        context.fill(CGRect(x: (size.width * share).rounded(), y: size.height * 0.72, width: size.width * 0.05, height: size.height * 0.26))
    }
}
