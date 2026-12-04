import CoreGraphics
import Foundation

/// An arrow of a pad, as an arrow key of a desktop.
enum Arrow: CaseIterable {
    case left, up, down, right
}

/// The pads of four arrows at the bottom of the screen.
enum Pad {
    /// How far the middle of a pad reaches from its centre, in halves of the pad.
    private static let middle: CGFloat = 1.0 / 3

    /// The part of a pad of `size` that a touch at `point` falls on. The lines from its corners
    /// through its middle cut it into four parts, one for each arrow. `nil` in the middle, a
    /// third of the pad on each side, where no arrow is meant.
    static func aim(at point: CGPoint, in size: CGSize) -> Arrow? {
        // Measured in halves of the pad, so that the cuts go through its corners
        let across = (point.x - size.width / 2) / (size.width / 2)
        let down = (point.y - size.height / 2) / (size.height / 2)
        if abs(across) < middle, abs(down) < middle { return nil }
        if abs(across) >= abs(down) { return across < 0 ? .left : .right }
        return down < 0 ? .up : .down
    }

    /// How long a touch is held before an arrow repeats, in steps, and how often it repeats then.
    private static let holdSteps = 8
    private static let holdStep = Duration.milliseconds(50)
    private static let repeating = Duration.milliseconds(100)

    /// What a touch on `arrow` does until it ends, when the task is cancelled: the arrow once, and
    /// again and again once the touch is held.
    ///
    /// The hold is counted in short steps, each after the main thread had its turn. Not in one
    /// sleep: the main thread stops for a while when the keyboard goes to the field of another
    /// item, and a touch that ended meanwhile is heard of only after the stop. One sleep would be
    /// over by then, and its arrow would move the cursor once more in the new field (#1587).
    @MainActor
    static func held(_ arrow: Arrow, _ onArrow: @escaping @MainActor (Arrow) -> Void) -> Task<Void, Never> {
        Task { @MainActor in
            onArrow(arrow)
            for _ in 0..<holdSteps {
                try? await Task.sleep(for: holdStep)
                if Task.isCancelled { return }
            }
            while !Task.isCancelled {
                onArrow(arrow)
                try? await Task.sleep(for: repeating)
            }
        }
    }
}
