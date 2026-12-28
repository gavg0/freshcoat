import AVFoundation
import VideoToolbox

/// The frame that is up, as a picture the agent can keep.
enum Snapshot {
    struct Source {
        let displayed: CVPixelBuffer?
        let loop: LoopFile?
        let position: CMTime
        let still: CVPixelBuffer?
        let pixels: CGSize
    }

    static func surface(of source: Source) throws -> (surface: IOSurface, from: String) {
        if let displayed = source.displayed { return (try copy(displayed, part: source.loop?.crop, to: source.pixels), "layer") }
        // While it moves the layer keeps its frame to itself.
        if let loop = source.loop {
            do {
                let image = try loop.frame(at: source.position)
                return (
                    try copy(try Stills.draw(image, width: image.width, height: image.height), part: loop.crop, to: source.pixels), "file"
                )
            } catch {
                Log.line("snapshot: no frame from the file, \(error.logged)")
            }
        }
        guard let still = source.still else { throw PictureError(description: "nothing is up") }
        return (try copy(still, part: nil, to: source.pixels), "still")
    }

    static func copy(_ whole: CVPixelBuffer, part: CGRect?, to pixels: CGSize) throws -> IOSurface {
        let buffer = try part.map { try cut(whole, to: $0) } ?? whole
        let own = CVBufferCopyAttachment(buffer, kCVImageBufferCGColorSpaceKey, nil).map { $0 as! CGColorSpace }
        let space = own.flatMap { $0.model == .rgb ? $0 : nil } ?? CGColorSpace(name: CGColorSpace.sRGB)!
        let copy = try Stills.buffer(width: max(1, Int(pixels.width.rounded())), height: max(1, Int(pixels.height.rounded())), space: space)
        var session: VTPixelTransferSession?
        VTPixelTransferSessionCreate(allocator: nil, pixelTransferSessionOut: &session)
        guard let session else { throw PictureError(description: "no pixel transfer") }
        VTSessionSetProperty(session, key: kVTPixelTransferPropertyKey_ScalingMode, value: kVTScalingMode_Trim)
        // The tags of the video are those of the still, so only the matrix is undone and no colour is converted.
        if own == nil {
            for (key, tag) in [
                (kCVImageBufferColorPrimariesKey, kCVImageBufferColorPrimaries_ITU_R_709_2),
                (
                    kCVImageBufferTransferFunctionKey,
                    CVBufferCopyAttachment(buffer, kCVImageBufferTransferFunctionKey, nil) as! CFString?
                        ?? kCVImageBufferTransferFunction_sRGB
                ),
            ] { CVBufferSetAttachment(copy, key, tag, .shouldPropagate) }
        }
        let status = VTPixelTransferSessionTransferImage(session, from: buffer, to: copy)
        guard status == noErr, let surface = CVPixelBufferGetIOSurface(copy)?.takeUnretainedValue() else {
            throw PictureError(description: "pixel transfer failed, \(status)")
        }
        return unsafeBitCast(surface, to: IOSurface.self)
    }

    /// The same pixels with a note of the part that is meant. The layer's own buffer mustn't be written on.
    private static func cut(_ whole: CVPixelBuffer, to part: CGRect) throws -> CVPixelBuffer {
        guard let surface = CVPixelBufferGetIOSurface(whole)?.takeUnretainedValue() else {
            throw PictureError(description: "a frame without a surface")
        }
        var made: Unmanaged<CVPixelBuffer>?
        CVPixelBufferCreateWithIOSurface(nil, surface, nil, &made)
        guard let buffer = made?.takeRetainedValue() else { throw PictureError(description: "no buffer for a part") }
        if let tags = CVBufferCopyAttachments(whole, .shouldPropagate) { CVBufferSetAttachments(buffer, tags, .shouldPropagate) }
        let (width, height) = (Double(CVPixelBufferGetWidth(whole)), Double(CVPixelBufferGetHeight(whole)))
        CVBufferSetAttachment(
            buffer, kCVImageBufferCleanApertureKey,
            [
                kCVImageBufferCleanApertureWidthKey: part.width * width, kCVImageBufferCleanApertureHeightKey: part.height * height,
                kCVImageBufferCleanApertureHorizontalOffsetKey: (part.midX - 0.5) * width,
                kCVImageBufferCleanApertureVerticalOffsetKey: (part.midY - 0.5) * height,
            ] as CFDictionary, .shouldPropagate)
        return buffer
    }
}
