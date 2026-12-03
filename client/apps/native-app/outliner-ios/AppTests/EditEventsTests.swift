import XCTest

@testable import PetaJournal

/// What the app records of the keyboard and the edit for a test of the screen (#1533). A test
/// of the screen that fails in the CI tells what the app did, and an app started by the user
/// records nothing.
@MainActor
final class EditEventsTests: XCTestCase {
    // 利用者が起動したアプリは、出来事を記録しない。出来事の文も作らない。
    func testAnAppStartedByTheUserRecordsNothingAndMakesNoWords() {
        let events = EditEvents(environment: [:])
        var made = false

        events.tell(word(&made))

        XCTAssertFalse(made)
        XCTAssertEqual(events.told, "")
        XCTAssertFalse(events.records, "the screen would get the element of the events")
    }

    // 画面のテストが起動したアプリは、出来事を、起きた時刻とともに、起きた順に記録する。
    func testAnAppStartedByATestOfTheScreenRecordsTheEventsInOrderWithTheirTimes() {
        var now: TimeInterval = 0
        let events = EditEvents(environment: ["PETA_ROOT": "/journal"], clock: { now })

        events.tell("the field of \"first\" took the keyboard")
        now = 1.3
        events.tell("the keeper took the keyboard")

        XCTAssertTrue(events.records)
        XCTAssertEqual(events.told, "0.0 the field of \"first\" took the keyboard; 1.3 the keeper took the keyboard")
    }

    // 記録は、新しい20件だけを残す。
    func testOnlyTheLastTwentyEventsAreKept() {
        let events = EditEvents(environment: ["PETA_ROOT": "/journal"], clock: { 0 })

        for number in 1...25 { events.tell("event \(number)") }

        XCTAssertTrue(events.told.hasPrefix("0.0 event 6; "), events.told)
        XCTAssertTrue(events.told.hasSuffix("; 0.0 event 25"), events.told)
    }

    private func word(_ made: inout Bool) -> String {
        made = true
        return "an event"
    }
}
