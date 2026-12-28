import CoreMedia
import Foundation

/// The rate of the picture on its way to moving or standing still, from whatever rate it had.
struct Ramp: Equatable {
    static let easeIn = 0.6
    static let runOut = 1.5

    let from: Double
    let to: Double
    let start: TimeInterval
    let length: TimeInterval

    /// Less way to go takes less time, so turning round in the middle never waits.
    init(to: Double, from: Double, at now: TimeInterval) {
        self.from = from
        self.to = to
        start = now
        length = abs(to - from) * (to > from ? Self.easeIn : Self.runOut)
    }

    func rate(at now: TimeInterval) -> Double {
        guard length > 0, now < start + length else { return to }
        let share = max(0, (now - start) / length)
        let eased = to > from ? share * share : 1 - (1 - share) * (1 - share)
        return from + (to - from) * eased
    }

    func isDone(at now: TimeInterval) -> Bool { now >= start + length }
}

/// Lays the turns of a loop one after the other on a timeline that only ever goes forward.
struct LoopClock: Equatable {
    /// When the first frame of each turn is due. Reading is ahead of showing, so more than one is alive.
    private(set) var turns: [CMTime]
    /// Where the samples handed over so far end.
    private(set) var end: CMTime

    /// `position` is the time in the file that is up at `now`.
    init(now: CMTime, position: CMTime) {
        turns = [now - position]
        end = now
    }

    func due(_ time: CMTime) -> CMTime { time + (turns.last ?? .zero) }

    mutating func handed(until time: CMTime) { end = max(end, time) }

    /// The file ran out: the next turn starts where its last frame ends.
    mutating func nextTurn(now: CMTime) {
        turns.append(end)
        while turns.count > 1, turns[1] <= now { turns.removeFirst() }
    }

    /// The time in the file that is up at `now`. While nothing is read no turn is added, so it is brought back into the file's length.
    func position(at now: CMTime, in length: CMTime = .positiveInfinity) -> CMTime {
        let time = max(.zero, now - (turns.last { $0 <= now } ?? turns[0]))
        guard length.isNumeric, length > .zero, time >= length else { return time }
        let rest = time - CMTimeMultiply(length, multiplier: Int32((time.seconds / length.seconds).rounded(.down)))
        return rest < .zero ? .zero : rest < length ? rest : rest - length
    }
}
