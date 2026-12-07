import Foundation
import PetaTypes
import XCTest

@testable import PetaShared

/// The keys typed while the core moves the edit, and the answers to its orders to put the keyboard
/// in a field (ADR 104, decisions 2 and 3).
final class KeyRelayTests: XCTestCase {
    private var holding = false
    private var log: [String] = []
    private lazy var relay = KeyRelay(
        holding: { [unowned self] in holding },
        hold: { [unowned self] in log.append("shell keyHeld \($0.key)") },
        answer: { [unowned self] in log.append("shell answer \($0)") })

    private func key(_ name: String) -> DeferredKey {
        DeferredKey(key: name, code: "", shiftKey: false, ctrlKey: false, altKey: false, metaKey: false)
    }

    // MARK: - The examples of the core

    private struct Enter: Decodable {
        let item: String
        let cursor: Int
    }

    private struct Order: Decodable {
        let item: String
        let replayKeys: [String]
    }

    private struct Step: Decodable {
        let by: String
        let enter: Enter?
        let key: String?
        let focusEditor: Order?
        let keyRelayHolding: Bool?
        let keyboardTaken: Bool?
        let keyHeld: String?
        /// What one other than the shell does, as the server that refuses a split. Only the core
        /// hears of it: the steps after it are what the core does then.
        let does: String?
        let insertKeys: [String]?
        let answer: String?
    }

    private struct Start: Decodable {
        let editing: String
    }

    private struct Example: Decodable {
        let id: String
        let start: Start
        let steps: [Step]
    }

    private struct File: Decodable {
        let focus: [Example]
    }

    /// The file of the examples, found from this file in the repository.
    private func examplesFile() -> URL {
        var url = URL(fileURLWithPath: #filePath)
        for _ in 0..<6 {
            url.deleteLastPathComponent()
        }
        return url.appendingPathComponent("tools/shell-check/common/races.json")
    }

    /// The lines a step of an example writes in the log: an inserted key is a line of its own.
    private func lines(_ step: Step) -> [String] {
        if let enter = step.enter { return ["user enter \(enter.item) \(enter.cursor)"] }
        if let key = step.key { return ["user key \(key)"] }
        if let does = step.does { return ["\(step.by) \(does)"] }
        if let order = step.focusEditor {
            return ["core focusEditor \(order.item) [\(order.replayKeys.joined(separator: " "))]"]
        }
        if let holding = step.keyRelayHolding { return ["core keyRelayHolding \(holding)"] }
        if let taken = step.keyboardTaken { return ["os keyboardTaken \(taken)"] }
        if let held = step.keyHeld { return ["shell keyHeld \(held)"] }
        if let keys = step.insertKeys { return keys.map { "shell insert \($0)" } }
        return ["shell answer \(step.answer ?? "")"]
    }

    /// Every example of the part `focus` of `races.json` (the common test `focus-races`): the
    /// shell holds the keys in the core while it holds them, and answers an order only after the
    /// field of its item took the keyboard, once the keys of the order are in the field.
    // コアの focus の例のすべてで、シェルは、コアが預かるあいだキーをコアに預け、注文には、その項目の入力欄がキーボードを取り、注文のキーを入れてから答える。
    func testEveryFocusExampleOfTheCoreHoldsTheKeysAndAnswersAfterTheKeyboard() throws {
        let file = try JSONDecoder().decode(File.self, from: Data(contentsOf: examplesFile()))
        var ran: [String] = []

        for example in file.focus {
            var shellLog: [String] = []
            var shellHolding = false
            var orders: UInt32 = 0
            var ordered: String?
            let shell = KeyRelay(
                holding: { shellHolding },
                hold: { shellLog.append("shell keyHeld \($0.key)") },
                answer: { _ in shellLog.append("shell answer focusEditor") })
            // The field of the edited item has the keyboard at the start
            shell.taken(example.start.editing, insert: { _ in }, press: { _ in }, later: { $0() })
            var expected: [String] = []

            for step in example.steps {
                expected += lines(step)
                switch step.by {
                case "user":
                    shellLog += lines(step)
                    // A key the core does not hold goes into the field, which the core hears of
                    if let key = step.key { XCTAssertTrue(shell.typed(key), example.id) }
                case "core":
                    shellLog += lines(step)
                    if let holding = step.keyRelayHolding {
                        shellHolding = holding
                    } else if let order = step.focusEditor {
                        orders += 1
                        ordered = order.item
                        shell.ordered(orders, item: order.item, keys: order.replayKeys.map(key))
                    }
                case "server":
                    shellLog += lines(step)
                case "os":
                    shellLog += lines(step)
                    // The keys go in, and the order is answered, through the function the screens
                    // call, with its next turn at once
                    shell.taken(
                        ordered ?? "", insert: { letters in shellLog += letters.map { "shell insert \($0)" } },
                        press: { shellLog.append("shell insert \($0.key)") }, later: { $0() })
                default:
                    continue
                }
            }
            XCTAssertEqual(shellLog, expected, example.id)
            ran.append(example.id)
        }
        XCTAssertFalse(ran.isEmpty)
        XCTAssertEqual(ran, file.focus.map(\.id))
    }

    // MARK: - The keys

    // コアが預かっていないときに打った文字と Backspace は、コアに預けられず、入力欄に入る。
    func testAKeyTypedWhileTheCoreDoesNotHoldGoesIntoTheField() {
        XCTAssertFalse(relay.typed("x"))
        XCTAssertFalse(relay.backspace())
        XCTAssertEqual(log, [])
    }

    // コアが預かっているとき、文字は1つずつ、改行は Enter として、Backspace もコアに預けられる。
    func testTheCoreHoldsEachLetterAndALineBreakAsEnter() {
        holding = true

        XCTAssertTrue(relay.typed("a😀\n"))
        XCTAssertTrue(relay.backspace())

        XCTAssertEqual(log, ["shell keyHeld a", "shell keyHeld 😀", "shell keyHeld Enter", "shell keyHeld Backspace"])
    }

    // MARK: - The orders

    // 注文には、その項目の入力欄がキーボードを取ったときだけ答える。
    func testAnOrderIsAnsweredOnlyWhenTheFieldOfItsItemTakesTheKeyboard() {
        relay.ordered(1, item: "b", keys: [])
        XCTAssertTrue(relay.waits)
        relay.taken("a") { _ in }
        XCTAssertEqual(log, [])

        relay.taken("b") { _ in }

        XCTAssertEqual(log, ["shell answer 1"])
        XCTAssertFalse(relay.waits)
    }

    // コアが、キーボードを持つ入力欄の項目に、渡し直すキーだけを持つ注文を出すとき（#1630 の hand_back）も、キーを入れてから答える。
    func testAnOrderWithKeysForTheFieldThatHasTheKeyboardPlaysThemAndIsAnsweredWhenTheFieldSaysItHasIt() {
        relay.taken("b") { _ in }

        relay.ordered(1, item: "b", keys: [key("x"), key("y")])
        XCTAssertTrue(relay.waits)
        XCTAssertEqual(log, [])

        relay.taken("b") { keys in self.log.append("play \(keys.map(\.key).joined())") }

        XCTAssertEqual(log, ["play xy", "shell answer 1"])
        XCTAssertFalse(relay.waits)
    }

    // 注文のキーは、打った順に、文字は入力欄に入れ、名前のあるキーはコアへそのまま押してから、答える。コアが預かっていても、押すキーはまた預けない（ADR 104 の決定2と3）。
    func testTheKeysOfAnOrderAreInsertedAndPressedInTheirOrderBeforeTheAnswer() {
        holding = true
        _ = relay.ordered(1, item: "b", keys: [key("x"), key("y"), KeyRelay.named("Enter")])

        relay.taken(
            "b", insert: { self.log.append("insert \($0)") }, press: { self.log.append("press \($0.key)") },
            later: { $0() })

        XCTAssertEqual(log, ["insert xy", "press Enter", "shell answer 1"])
    }

    // 名前のあるキーより前の文字は、入力欄がキーボードを取ったときにすぐ入る。名前のあるキーを押すことと答えは、次の番に回る。画面を描く間に、コアの見せるものを変えないためである（PR #826）。
    func testTheLettersGoInAtOnceAndTheNamedKeysAndTheAnswerComeInTheNextTurn() {
        holding = true
        _ = relay.ordered(1, item: "b", keys: [key("x"), KeyRelay.named("Enter")])
        var next: [() -> Void] = []

        relay.taken(
            "b", insert: { self.log.append("insert \($0)") }, press: { self.log.append("press \($0.key)") },
            later: { next.append($0) })

        XCTAssertEqual(log, ["insert x"])
        XCTAssertTrue(relay.waits)
        for step in next { step() }
        XCTAssertEqual(log, ["insert x", "press Enter", "shell answer 1"])
        XCTAssertFalse(relay.waits)
    }

    // その1番の間に打ったキーは、コアが預かる。注文の名前のあるキーより後ろに打ったキーなので、注文のキーの後ろに並ぶ。
    func testAKeyTypedBeforeTheNextTurnIsHeldByTheCoreBehindTheKeysOfTheOrder() {
        holding = true
        _ = relay.ordered(1, item: "b", keys: [key("x"), KeyRelay.named("Enter")])
        var next: [() -> Void] = []
        relay.taken(
            "b", insert: { self.log.append("insert \($0)") }, press: { self.log.append("press \($0.key)") },
            later: { next.append($0) })

        XCTAssertTrue(relay.typed("y"))
        for step in next { step() }

        XCTAssertEqual(log, ["insert x", "shell keyHeld y", "press Enter", "shell answer 1"])
    }

    // 押したキーの後ろのキーは、押したあとにコアが預かっていれば、コアに預ける。押したキーが、編集をほかの項目へ移したためである。
    func testTheKeysBehindAPressedKeyGoToTheCoreWhileItHolds() {
        holding = true
        _ = relay.ordered(1, item: "b", keys: [key("x"), KeyRelay.named("Enter"), key("y"), key("z")])

        relay.taken(
            "b", insert: { self.log.append("insert \($0)") }, press: { self.log.append("press \($0.key)") },
            later: { $0() })

        XCTAssertEqual(log, ["insert x", "press Enter", "shell keyHeld y", "shell keyHeld z", "shell answer 1"])
    }

    // 押したあとにコアが預かっていなければ、後ろのキーも、同じ入力欄に順に入る。
    func testTheKeysBehindAPressedKeyGoInWhenTheCoreHoldsNoMore() {
        _ = relay.ordered(1, item: "b", keys: [key("x"), KeyRelay.named("Backspace"), key("y")])

        relay.taken(
            "b", insert: { self.log.append("insert \($0)") }, press: { self.log.append("press \($0.key)") },
            later: { $0() })

        XCTAssertEqual(log, ["insert x", "press Backspace", "insert y", "shell answer 1"])
    }

    // 項目のない注文には、すぐに答える。
    func testAnOrderForNoItemIsAnsweredAtOnce() {
        relay.ordered(1, item: nil, keys: [key("x")])

        XCTAssertEqual(log, ["shell answer 1"])
    }

    // 同じ項目への注文のキーは、答えより前に、まとめて1度だけ入れられる。
    func testTheKeysOfTheOrdersArePlayedOnceBeforeTheAnswers() {
        relay.ordered(1, item: "b", keys: [key("x")])
        relay.ordered(2, item: "b", keys: [key("y")])

        relay.taken("b") { keys in self.log.append(keys.map(\.key).joined()) }
        relay.taken("b") { _ in self.log.append("again") }

        XCTAssertEqual(log, ["xy", "shell answer 1", "shell answer 2"])
    }

    // キーボードを失った入力欄への注文には答え、そのキーは捨てる。
    func testAnOrderForAFieldThatLostTheKeyboardIsAnsweredAndItsKeysGo() {
        relay.taken("b") { _ in }
        relay.ordered(1, item: "b", keys: [key("x")])

        relay.lost("b")
        relay.taken("b") { _ in self.log.append("played") }

        XCTAssertEqual(log, ["shell answer 1"])
    }

    // ほかの項目への新しい注文が来たら、待っていた注文には答え、そのキーは捨てる。stickies-win の FocusOrders と同じ、開発者が決めるまでの仮の形である。名前のあるキー（Enter など）が、ほかの項目で効かない。
    func testAnOrderThatANewerOrderForAnotherItemTookThePlaceOfIsAnsweredAndItsKeysAreDropped() {
        relay.ordered(1, item: "b", keys: [key("x"), key("Enter")])

        relay.ordered(2, item: "c", keys: [key("y")])

        XCTAssertEqual(log, ["shell answer 1"])
        XCTAssertTrue(relay.waits)
        relay.taken("c") { keys in self.log.append("play \(keys.map(\.key).joined())") }
        XCTAssertEqual(log, ["shell answer 1", "play y", "shell answer 2"])
        XCTAssertFalse(relay.waits)
    }

    // 古い項目が行からなくなるのが、新しい注文の前でもあとでも、結果は同じである。古い注文には答え、そのキーは捨てる。
    func testAnOrderForAnItemGoneBeforeANewerOrderEndsAsWhenTheNewerOrderCameFirst() {
        relay.ordered(1, item: "b", keys: [key("x")])
        relay.shown(["a", "c"])

        relay.ordered(2, item: "c", keys: [key("y")])

        relay.taken("c") { keys in self.log.append("play \(keys.map(\.key).joined())") }
        XCTAssertEqual(log, ["shell answer 1", "play y", "shell answer 2"])
    }

    // 注文の項目が、描き直しで行からなくなったら（読み直しで消えた）、その注文には答える。その入力欄は、もうキーボードを取らない。id が変わった項目も行からなくなるので、ここで答え、そのキーは捨てる（新しい id の入力欄には渡らない。直っていない窓）。
    func testAnOrderForAnItemThatIsNoLongerInTheRowsIsAnswered() {
        relay.ordered(1, item: "b", keys: [key("x")])

        relay.shown(["a", "c"])

        XCTAssertEqual(log, ["shell answer 1"])
        XCTAssertFalse(relay.waits)
    }

    // 注文が来たあとに、コアがほかの項目にカーソルを置く request を出したら、その注文は追い越された。答え、そのキーは捨てる。その入力欄は、もうキーボードを取らない（#1575）。
    func testAnOrderThatARequestForAnotherItemOvertookIsAnsweredAndItsKeysAreDropped() {
        relay.ordered(1, item: "b", keys: [key("x")], request: 5)

        relay.asked(6, item: "a")

        XCTAssertEqual(log, ["shell answer 1"])
        XCTAssertFalse(relay.waits)
        relay.taken("b") { _ in self.log.append("played") }
        XCTAssertEqual(log, ["shell answer 1"])
    }

    // 同じ項目への request は、番号が進んでも、注文を追い越さない。注文は、その入力欄がキーボードを取るまで待つ。
    func testARequestForTheItemOfTheOrderDoesNotOvertakeIt() {
        relay.ordered(1, item: "b", keys: [], request: 5)

        relay.asked(6, item: "b")

        XCTAssertEqual(log, [])
        XCTAssertTrue(relay.waits)
    }

    // 注文が来たときの request は、ほかの項目を名指していても、注文を追い越さない。コアは、request なしに注文を出すことがある（入力欄が移ったあとの注文など）。
    func testTheRequestThatWasThereWhenTheOrderCameDoesNotOvertakeIt() {
        relay.ordered(1, item: "b", keys: [], request: 5)

        relay.asked(5, item: "a")

        XCTAssertEqual(log, [])
        XCTAssertTrue(relay.waits)
    }

    // 行にある項目への注文は、描き直しのあとも、その入力欄がキーボードを取るまで待つ。
    func testAnOrderForAnItemInTheRowsGoesOnWaiting() {
        relay.ordered(1, item: "b", keys: [])

        relay.shown(["a", "b"])

        XCTAssertEqual(log, [])
        XCTAssertTrue(relay.waits)
    }
}
