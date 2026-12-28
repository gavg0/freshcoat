// Parts follow LiveWall and Phosphene, see ../NOTICE.md.
import AVFoundation

/// A loop on disk, opened once: the track's description is known before the screen locks.
final class LoopFile {
    let path: String
    let crop: CGRect?
    private let asset: AVURLAsset
    private let track: AVAssetTrack
    private let size: CGSize
    let length: CMTime

    private init(path: String, crop: CGRect?, asset: AVURLAsset, track: AVAssetTrack, size: CGSize, length: CMTime) {
        self.path = path
        self.crop = crop
        self.asset = asset
        self.track = track
        self.size = size
        self.length = length
    }

    static func open(_ path: String, crop: CGRect?, then: @escaping (Result<LoopFile, Error>) -> Void) {
        let asset = AVURLAsset(url: URL(fileURLWithPath: path), options: [AVURLAssetPreferPreciseDurationAndTimingKey: true])
        Task {
            do {
                guard let track = try await asset.loadTracks(withMediaType: .video).first else {
                    throw PictureError(description: "no video in it")
                }
                let (size, range) = try await track.load(.naturalSize, .timeRange)
                guard size.width > 0, size.height > 0, range.duration > .zero else { throw PictureError(description: "an empty video") }
                then(.success(LoopFile(path: path, crop: crop, asset: asset, track: track, size: size, length: range.duration)))
            } catch {
                then(.failure(error))
            }
        }
    }

    /// Reads on from `position`. The samples stay compressed: the layer decodes them.
    func reader(from position: CMTime) throws -> LoopReader {
        let reader = try AVAssetReader(asset: asset)
        if position > .zero { reader.timeRange = CMTimeRange(start: position, duration: .positiveInfinity) }
        let output = AVAssetReaderTrackOutput(track: track, outputSettings: nil)
        output.alwaysCopiesSampleData = false
        guard reader.canAdd(output) else { throw PictureError(description: "the reader refuses the track") }
        reader.add(output)
        guard reader.startReading() else { throw reader.error ?? PictureError(description: "the reader doesn't start") }
        return LoopReader(reader: reader, output: output)
    }

    /// One frame, for when the layer doesn't give its own.
    func frame(at position: CMTime) throws -> CGImage {
        let generator = AVAssetImageGenerator(asset: asset)
        generator.requestedTimeToleranceBefore = .zero
        generator.requestedTimeToleranceAfter = .zero
        generator.dynamicRangePolicy = .forceSDR
        let done = DispatchSemaphore(value: 0)
        var result: Result<CGImage, Error> = .failure(PictureError(description: "no answer"))
        generator.generateCGImageAsynchronously(for: position) { image, _, error in
            result = image.map { .success($0) } ?? .failure(error ?? PictureError(description: "no frame"))
            done.signal()
        }
        guard done.wait(timeout: .now() + 1) == .success else {
            generator.cancelAllCGImageGeneration()
            throw PictureError(description: "no frame after a second")
        }
        return try result.get()
    }

    /// Where the whole video lies when the part to be seen fills `bounds`.
    func frame(filling bounds: CGRect) -> CGRect {
        guard let crop else { return bounds }
        let scale = max(bounds.width / (crop.width * size.width), bounds.height / (crop.height * size.height))
        let whole = CGSize(width: size.width * scale, height: size.height * scale)
        // The crop counts from the top, layers count from the bottom.
        return CGRect(
            x: bounds.midX - crop.midX * whole.width, y: bounds.midY - (1 - crop.midY) * whole.height, width: whole.width,
            height: whole.height)
    }
}

struct LoopReader {
    let reader: AVAssetReader
    let output: AVAssetReaderTrackOutput

    /// The next sample, moved to its place on the timeline of `clock`. Nil at the end of the file.
    func next(on clock: LoopClock) throws -> CMSampleBuffer? {
        while let sample = output.copyNextSampleBuffer() {
            guard sample.numSamples > 0, sample.presentationTimeStamp.isNumeric else { continue }
            return try placed(sample, on: clock)
        }
        if reader.status == .failed { throw reader.error ?? PictureError(description: "reading stopped") }
        return nil
    }

    func cancel() { reader.cancelReading() }

    private func placed(_ sample: CMSampleBuffer, on clock: LoopClock) throws -> CMSampleBuffer {
        let decode = sample.decodeTimeStamp
        var timing = CMSampleTimingInfo(
            duration: sample.duration, presentationTimeStamp: clock.due(sample.presentationTimeStamp),
            decodeTimeStamp: decode.isNumeric ? clock.due(decode) : .invalid
        )
        var copy: CMSampleBuffer?
        let status = CMSampleBufferCreateCopyWithNewTiming(
            allocator: nil, sampleBuffer: sample, sampleTimingEntryCount: 1, sampleTimingArray: &timing, sampleBufferOut: &copy
        )
        guard let copy else { throw PictureError(description: "a sample can't be placed, \(status)") }
        return copy
    }
}
