package com.sosuisha.petajournal.shell

import com.sosuisha.petajournal.types.DeferredKey
import java.io.File
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The keys typed while the core moves the edit, and the answers to its orders to put the keyboard
 * in a field (ADR 104, decisions 2 and 3).
 */
class KeyRelayTest {
    private var holding = false
    private val log = mutableListOf<String>()
    private val relay =
        KeyRelay(
            holding = { holding },
            hold = { log += "shell keyHeld ${it.key}" },
            answer = { log += "shell answer $it" },
        )

    private fun key(name: String) = DeferredKey(name, "", false, false, false, false)

    /** The file of the examples, found in a folder above the one Gradle runs the tests in. */
    private fun examplesFile(): File =
        generateSequence(File("").absoluteFile) { it.parentFile }
            .map { File(it, "tools/shell-check/common/races.json") }
            .first { it.isFile }

    /** The lines a step of an example writes in the log: an inserted key is a line of its own. */
    private fun lines(step: JSONObject): List<String> =
        when {
            step.has("enter") -> {
                val enter = step.getJSONObject("enter")
                listOf("user enter ${enter.getString("item")} ${enter.getInt("cursor")}")
            }
            step.has("key") -> listOf("user key ${step.getString("key")}")
            // Only the core hears of it: what follows comes from the core
            step.has("does") -> listOf("${step.getString("by")} ${step.getString("does")}")
            step.has("focusEditor") -> {
                val order = step.getJSONObject("focusEditor")
                val keys =
                    order.getJSONArray("replayKeys").let { a ->
                        (0 until a.length()).map(a::getString)
                    }
                listOf("core focusEditor ${order.getString("item")} [${keys.joinToString(" ")}]")
            }
            step.has("keyRelayHolding") ->
                listOf("core keyRelayHolding ${step.getBoolean("keyRelayHolding")}")
            step.has("keyboardTaken") ->
                listOf("os keyboardTaken ${step.getBoolean("keyboardTaken")}")
            step.has("keyHeld") -> listOf("shell keyHeld ${step.getString("keyHeld")}")
            step.has("insertKeys") ->
                step.getJSONArray("insertKeys").let { a ->
                    (0 until a.length()).map { "shell insert ${a.getString(it)}" }
                }
            else -> listOf("shell answer ${step.getString("answer")}")
        }

    // Every example of the part `focus` of races.json (the common test `focus-races`): the shell
    // holds the keys in the core while it holds them, and answers an order only after the field of
    // its item took the keyboard, once the keys of the order are in the field
    // races.jsonのfocusの例は、どれも、シェルがキーをコアに預け、項目の入力欄がキーボードを取ってから命令に答える。
    @Test
    fun everyFocusExampleOfTheCoreHoldsTheKeysAndAnswersAfterTheKeyboard() {
        val examples = JSONObject(examplesFile().readText()).getJSONArray("focus")
        val ran = mutableListOf<String>()
        for (e in 0 until examples.length()) {
            val example = examples.getJSONObject(e)
            val id = example.getString("id")
            var shellLog = mutableListOf<String>()
            var shellHolding = false
            var orders = 0u
            var ordered: String? = null
            val shell =
                KeyRelay(
                    holding = { shellHolding },
                    hold = { shellLog += "shell keyHeld ${it.key}" },
                    answer = { shellLog += "shell answer focusEditor" },
                )
            // The field of the edited item has the keyboard at the start
            shell.taken(example.getJSONObject("start").getString("editing")) {}
            val steps = example.getJSONArray("steps")
            val expected = mutableListOf<String>()
            for (s in 0 until steps.length()) {
                val step = steps.getJSONObject(s)
                expected += lines(step)
                when (step.getString("by")) {
                    "shell" -> continue
                    "user" -> {
                        shellLog += lines(step)
                        // A key the core does not hold goes into the field, which the core hears of
                        if (step.has("key")) assertTrue(id, shell.typed(step.getString("key")))
                    }
                    "core" -> {
                        shellLog += lines(step)
                        if (step.has("keyRelayHolding")) {
                            shellHolding = step.getBoolean("keyRelayHolding")
                        } else {
                            val order = step.getJSONObject("focusEditor")
                            val keys = order.getJSONArray("replayKeys")
                            orders += 1u
                            ordered = order.getString("item")
                            shell.ordered(
                                orders,
                                ordered,
                                (0 until keys.length()).map { key(keys.getString(it)) },
                            )
                        }
                    }
                    "server" -> shellLog += lines(step)
                    "os" -> {
                        shellLog += lines(step)
                        shell.taken(ordered!!) { keys ->
                            keys.forEach { shellLog += "shell insert ${it.key}" }
                        }
                    }
                }
            }
            assertEquals(id, expected, shellLog)
            ran += id
            shellLog = mutableListOf()
        }
        assertTrue(ran.isNotEmpty())
        assertEquals(
            (0 until examples.length()).map { examples.getJSONObject(it).getString("id") },
            ran,
        )
    }

    // コアがキーを預かっていない間に打ったキーは、入力欄に入る。コアには何も渡らない。
    @Test
    fun aKeyTypedWhileTheCoreDoesNotHoldGoesIntoTheField() {
        assertFalse(relay.typed("x"))
        assertFalse(relay.backspace())
        assertEquals(emptyList<String>(), log)
    }

    // コアがキーを預かっている間は、文字を1つずつ、改行をEnterとして預ける。Backspaceも預ける。
    @Test
    fun theCoreHoldsEachLetterAndALineBreakAsEnter() {
        holding = true

        assertTrue(relay.typed("a😀\n"))
        assertTrue(relay.backspace())

        assertEquals(
            listOf(
                "shell keyHeld a",
                "shell keyHeld 😀",
                "shell keyHeld Enter",
                "shell keyHeld Backspace",
            ),
            log,
        )
    }

    // キーボードを移す命令には、その項目の入力欄がキーボードを取ったときに初めて答える。
    @Test
    fun anOrderIsAnsweredOnlyWhenTheFieldOfItsItemTakesTheKeyboard() {
        assertFalse(relay.ordered(1u, "b", emptyList()))
        relay.taken("a") {}
        assertEquals(emptyList<String>(), log)

        relay.taken("b") {}

        assertEquals(listOf("shell answer 1"), log)
        assertTrue(relay.hasKeyboard("b"))
        assertFalse(relay.hasKeyboard("a"))
    }

    // すでにキーボードを持つ入力欄への命令は、持っていると返す。
    @Test
    fun anOrderForAFieldThatHasTheKeyboardSaysSo() {
        relay.taken("b") {}

        assertTrue(relay.ordered(1u, "b", emptyList()))
    }

    // 項目のない命令には、すぐに答える。
    @Test
    fun anOrderForNoItemIsAnsweredAtOnce() {
        assertFalse(relay.ordered(1u, null, listOf(key("x"))))

        assertEquals(listOf("shell answer 1"), log)
    }

    // 命令のキーは、答えの前に1回だけ入力欄に入る。
    @Test
    fun theKeysOfTheOrdersArePlayedOnceBeforeTheAnswers() {
        relay.ordered(1u, "b", listOf(key("x")))
        relay.ordered(2u, "b", listOf(key("y")))

        relay.taken("b") { keys -> log += keys.joinToString("") { it.key } }
        relay.taken("b") { log += "again" }

        assertEquals(listOf("xy", "shell answer 1", "shell answer 2"), log)
    }

    // キーボードを失った入力欄への命令には答え、そのキーは捨てる。
    @Test
    fun anOrderForAFieldThatLostTheKeyboardIsAnsweredAndItsKeysGo() {
        relay.taken("b") {}
        relay.ordered(1u, "b", listOf(key("x")))
        relay.ordered(2u, "c", emptyList())

        relay.lost("b")
        relay.taken("b") { log += "played" }

        assertEquals(listOf("shell answer 1"), log)
        assertFalse(relay.hasKeyboard("c"))
    }

    // ほかの入力欄がキーボードを失っても、キーボードを持つ入力欄は持ったままである。
    @Test
    fun anotherFieldLosingTheKeyboardKeepsTheOneThatHasIt() {
        relay.taken("b") {}

        relay.lost("a")

        assertTrue(relay.hasKeyboard("b"))
    }

    // コードのないキーは文字で、コードのあるキーは文字ではない。
    @Test
    fun lettersHaveNoCode() {
        assertTrue(KeyRelay.isLetter(key("x")))
        assertFalse(KeyRelay.isLetter(DeferredKey("Enter", "Enter", false, false, false, false)))
    }
}
