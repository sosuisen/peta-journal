import XCTest

@testable import PetaJournal

/// Which arrow of a pad a touch falls on. The pad here is 90 wide and 60 high.
final class PadTests: XCTestCase {
    private func at(_ x: CGFloat, _ y: CGFloat) -> Arrow? {
        Pad.aim(at: CGPoint(x: x, y: y), in: CGSize(width: 90, height: 60))
    }

    // 端の近くへのタッチは、その向きの矢印になる。
    func testATouchNearAnEdgeIsTheArrowOfThatSide() {
        XCTAssertEqual(at(2, 30), .left)
        XCTAssertEqual(at(88, 30), .right)
        XCTAssertEqual(at(45, 2), .up)
        XCTAssertEqual(at(45, 58), .down)
    }

    // 矢印の絵の上でなくても、角から角への線で分けた範囲なら、その向きになる。
    func testThePartsAreCutByTheLinesFromCornerToCorner() {
        // Near the left top corner: a little more to the left than up
        XCTAssertEqual(at(5, 4), .left)
        // A little more up than to the left
        XCTAssertEqual(at(7, 4), .up)
        // Near the right bottom corner, more down than to the right
        XCTAssertEqual(at(84, 58), .down)
    }

    // 真ん中の3分の1の範囲は、どの向きでもない。
    func testTheMiddleThirdIsNoArrow() {
        XCTAssertNil(at(45, 30))
        XCTAssertNil(at(31, 21))
        XCTAssertNil(at(59, 39))
    }

    // 真ん中の範囲のすぐ外は、矢印になる。
    func testJustOutsideTheMiddleIsAnArrow() {
        XCTAssertEqual(at(29, 30), .left)
        XCTAssertEqual(at(45, 41), .down)
    }

    // 押してすぐ離したタッチは、矢印を1回だけ動かす。キーボードがほかの欄へ移る間のように、メインスレッドが止まっていて、離したことが遅れて届いても、2回目は動かない（#1587 の A）。
    @MainActor
    func testATouchThatEndsWhileTheMainThreadIsStoppedMovesOnce() async throws {
        var arrows: [Arrow] = []
        let touch = Pad.held(.right) { arrows.append($0) }
        let ended = expectation(description: "the touch ended")
        // The touch ends a moment after it began, while the main thread is stopped for longer than
        // a touch is held before its arrow repeats. The end is heard of after the stop
        // A time wait on purpose: the test is about the time the pad counts while the thread stops
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) {
            touch.cancel()
            ended.fulfill()
        }
        // A time wait on purpose: it is the stop of the main thread
        DispatchQueue.main.async { Thread.sleep(forTimeInterval: 0.6) }

        await fulfillment(of: [ended], timeout: 5)
        // A time wait on purpose: a second arrow would come within the time of a repeat
        try await Task.sleep(for: .milliseconds(300))

        XCTAssertEqual(arrows, [.right])
    }

    // 押し続けたタッチは、少し待ってから、矢印を繰り返す。
    @MainActor
    func testATouchThatIsHeldRepeatsItsArrow() async throws {
        var arrows: [Arrow] = []
        let touch = Pad.held(.left) { arrows.append($0) }

        // A time wait on purpose: the touch is held for longer than the pad waits before it repeats
        try await Task.sleep(for: .milliseconds(800))
        touch.cancel()

        XCTAssertGreaterThan(arrows.count, 2)
        XCTAssertEqual(Set(arrows), [.left])
    }
}
