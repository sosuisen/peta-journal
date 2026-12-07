import Foundation
import PetaTypes
import XCTest

@testable import PetaShared

/// The numbers of the bodies that the shell told the core, and when a field takes the body of a
/// row (ADR 104, decision 1).
final class ToldBodiesTests: XCTestCase {
    private func row(_ id: String, _ body: String = "", told: UInt64 = 0) -> Row {
        Row(
            item: Item(
                id: id, pageId: "page", dirPath: "", name: "", itemType: "", createdDate: 0, modifiedDate: 0,
                idx: "", level: 1, body: body, collapsed: false, types: [], properties: [:], transcludeItemId: nil),
            bodyModel: RichText(blocks: []), position: 0, indentPx: 0, isEditing: false, isSelected: false,
            isCollapsed: false, hasChildren: false, headingLevel: 0, isHeading: false, headingLine: false,
            firstLineScale: 1, task: nil, hasOwnZoom: false, isTransclusion: false, isBrokenTransclusion: false,
            showBullet: true,
            effectiveZoom: 1, dateHeader: nil, suggestionsVisible: false, told: told)
    }

    // MARK: - The examples of the core

    private struct Body: Decodable {
        let body: String
        let item: String
        let told: UInt64
    }

    private struct Start: Decodable {
        let field: String
        let item: String
        let last: UInt64
    }

    private struct Step: Decodable {
        let by: String
        let field: String?
        let last: UInt64?
        let type: String?
        let undo: Bool?
        let tell: Body?
        let overwrite: Bool?
        let row: Body?
    }

    private struct Example: Decodable {
        let id: String
        let start: Start
        let steps: [Step]
    }

    private struct File: Decodable {
        let told: [Example]
    }

    /// The file of the examples, found from this file in the repository.
    private func examplesFile() -> URL {
        var url = URL(fileURLWithPath: #filePath)
        for _ in 0..<6 {
            url.deleteLastPathComponent()
        }
        return url.appendingPathComponent("tools/shell-check/common/races.json")
    }

    /// Every example of the part `told` of `races.json` (the common test `told-races`): the
    /// field takes the body of a row only when the row tells the last number of the item.
    // コアの told の例のすべてで、入力欄は、行が項目の最後の番号を告げるときだけ、行の本文を取る。
    func testEveryToldExampleOfTheCoreWritesTheFieldOnlyAtTheLastNumber() throws {
        let file = try JSONDecoder().decode(File.self, from: Data(contentsOf: examplesFile()))
        var ran: [String] = []

        for example in file.told {
            let item = example.start.item
            var numbers = ToldBodies()
            for _ in 0..<example.start.last { _ = numbers.next(for: item) }
            var field = example.start.field

            for step in example.steps {
                switch step.by {
                case "user":
                    if let typed = step.type {
                        field = typed
                        let number = numbers.next(for: item)
                        if let last = step.last { XCTAssertEqual(number, last, example.id) }
                    }
                    // An undo changes the body in the core: the row of the core shows it
                    XCTAssertTrue(step.type != nil || step.undo == true, example.id)
                case "shell":
                    let tell = try XCTUnwrap(step.tell, example.id)
                    XCTAssertEqual(tell.body, field, example.id)
                    XCTAssertEqual(tell.told, numbers.last(of: tell.item), example.id)
                case "core":
                    let row = try XCTUnwrap(step.row, example.id)
                    let overwrite = numbers.mayOverwrite(row.item, told: row.told, composing: false)
                    XCTAssertEqual(overwrite, step.overwrite, example.id)
                    if overwrite { field = row.body }
                default:
                    XCTFail("\(example.id): a step by \(step.by)")
                }
                if let after = step.field { XCTAssertEqual(field, after, example.id) }
            }
            ran.append(example.id)
        }

        XCTAssertFalse(ran.isEmpty)
        XCTAssertEqual(ran, file.told.map(\.id))
    }

    // MARK: - The numbers

    // 番号は、項目ごとに1から上がる。
    func testTheNumbersOfAnItemGoUpFromOne() {
        var numbers = ToldBodies()

        XCTAssertEqual(numbers.last(of: "a"), 0)
        XCTAssertEqual(numbers.next(for: "a"), 1)
        XCTAssertEqual(numbers.next(for: "a"), 2)
        XCTAssertEqual(numbers.next(for: "b"), 1)
        XCTAssertEqual(numbers.last(of: "a"), 2)
    }

    // 番号のない新しい項目の入力欄は、0を告げる行から書かれる。
    func testANewItemIsWrittenFromARowAtZero() {
        let numbers = ToldBodies()

        XCTAssertTrue(numbers.mayOverwrite(with: row("new", told: 0), composing: false))
    }

    // 変換中の語があるあいだは、最後の番号を告げる行でも、入力欄は書かれない。
    func testAWordBeingComposedKeepsTheFieldAtTheLastNumber() {
        let numbers = ToldBodies()

        XCTAssertFalse(numbers.mayOverwrite(with: row("a", told: 0), composing: true))
    }

    // 最後の番号より遅れた番号を告げる行では、入力欄は書かれず、最後の番号を告げる行では書かれる。
    func testARowBehindTheLastNumberKeepsTheField() {
        var numbers = ToldBodies()
        _ = numbers.next(for: "a")
        _ = numbers.next(for: "a")

        XCTAssertFalse(numbers.mayOverwrite(with: row("a", told: 1), composing: false))
        XCTAssertTrue(numbers.mayOverwrite(with: row("a", told: 2), composing: false))
    }

    // 行からなくなった項目の番号は消え、残った項目の番号は保たれる。
    func testTheNumberOfAnItemThatLeftTheRowsGoes() {
        var numbers = ToldBodies()
        numbers.follow([row("a"), row("b")])
        _ = numbers.next(for: "a")
        _ = numbers.next(for: "b")

        numbers.follow([row("b", told: 1)])

        XCTAssertEqual(numbers.last(of: "a"), 0)
        XCTAssertEqual(numbers.last(of: "b"), 1)
    }

    // ほかのページが開くと、それまでの項目の番号は消える。
    func testTheNumbersGoWhenAnotherPageOpens() {
        var numbers = ToldBodies()
        numbers.follow([row("a")])
        _ = numbers.next(for: "a")

        numbers.follow([row("x"), row("y")])

        XCTAssertEqual(numbers.last(of: "a"), 0)
        XCTAssertEqual(numbers.last(of: "x"), 0)
    }

    // 項目が新しい id になると、番号は新しい id へ移る。
    func testTheNumberMovesToTheNewIdOfAnItem() {
        var numbers = ToldBodies()
        numbers.follow([row("a"), row("lost"), row("c")])
        _ = numbers.next(for: "lost")
        _ = numbers.next(for: "lost")

        numbers.follow([row("a"), row("made", told: 2), row("c")])

        XCTAssertEqual(numbers.last(of: "lost"), 0)
        XCTAssertEqual(numbers.last(of: "made"), 2)
        XCTAssertTrue(numbers.mayOverwrite(with: row("made", told: 2), composing: false))
    }

    // なくなった項目の位置に来た、その番号を告げない別の項目は、0から始まる。
    func testAnotherItemInThePlaceOfOneThatWentStartsAtZero() {
        var numbers = ToldBodies()
        numbers.follow([row("a"), row("b")])
        _ = numbers.next(for: "b")

        numbers.follow([row("a"), row("new", told: 0)])

        XCTAssertEqual(numbers.last(of: "new"), 0)
        XCTAssertEqual(numbers.last(of: "b"), 0)
    }

    // 行に残る項目は、ほかの項目が加わっても番号を保つ。
    func testAnItemThatStaysKeepsItsNumber() {
        var numbers = ToldBodies()
        numbers.follow([row("a")])
        _ = numbers.next(for: "a")

        numbers.follow([row("new"), row("a", told: 1)])

        XCTAssertEqual(numbers.last(of: "a"), 1)
        XCTAssertEqual(numbers.last(of: "new"), 0)
    }
}
