package com.sosuisha.petajournal.shell

import com.sosuisha.petajournal.types.Item
import com.sosuisha.petajournal.types.RichText
import com.sosuisha.petajournal.types.Row
import java.io.File
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The numbers of the bodies that the shell told the core, and when a field takes the body of a row
 * (ADR 104, decision 1).
 */
class ToldBodiesTest {
    private fun row(id: String, told: ULong = 0uL) =
        Row(
            item =
                Item(
                    id = id,
                    pageId = "page",
                    dirPath = "",
                    name = "",
                    itemType = "",
                    createdDate = 0,
                    modifiedDate = 0,
                    idx = "",
                    level = 1,
                    body = "",
                    collapsed = false,
                    types = emptyList(),
                    properties = emptyMap(),
                ),
            bodyModel = RichText(emptyList()),
            position = 0u,
            indentPx = 0,
            isEditing = false,
            isSelected = false,
            isCollapsed = false,
            hasChildren = false,
            headingLevel = 0u,
            isHeading = false,
            headingLine = false,
            firstLineScale = 1.0f,
            hasOwnZoom = false,
            isTransclusion = false,
            isBrokenTransclusion = false,
            showBullet = true,
            effectiveZoom = 1.0,
            suggestionsVisible = false,
            told = told,
        )

    /** The file of the examples, found in a folder above the one Gradle runs the tests in. */
    private fun examplesFile(): File =
        generateSequence(File("").absoluteFile) { it.parentFile }
            .map { File(it, "tools/shell-check/common/races.json") }
            .first { it.isFile }

    // Every example of the part `told` of races.json (the common test `told-races`): the field
    // takes the body of a row only when the row tells the last number of the item
    // races.jsonのtoldの例は、どれも、行が項目の最後の番号を示すときだけ、入力欄が行の本文を取る。
    @Test
    fun everyToldExampleOfTheCoreWritesTheFieldOnlyAtTheLastNumber() {
        val examples = JSONObject(examplesFile().readText()).getJSONArray("told")
        val ran = mutableListOf<String>()
        for (e in 0 until examples.length()) {
            val example = examples.getJSONObject(e)
            val id = example.getString("id")
            val start = example.getJSONObject("start")
            val item = start.getString("item")
            val numbers = ToldBodies()
            repeat(start.getLong("last").toInt()) { numbers.next(item) }
            var field = start.getString("field")
            val steps = example.getJSONArray("steps")
            for (s in 0 until steps.length()) {
                val step = steps.getJSONObject(s)
                when (step.getString("by")) {
                    "user" ->
                        if (step.has("type")) {
                            field = step.getString("type")
                            val number = numbers.next(item)
                            if (step.has("last"))
                                assertEquals(id, step.getLong("last"), number.toLong())
                        } else {
                            // An undo changes the body in the core: the row of the core shows it
                            assertTrue(id, step.getBoolean("undo"))
                        }
                    "shell" -> {
                        val tell = step.getJSONObject("tell")
                        assertEquals(id, field, tell.getString("body"))
                        assertEquals(
                            id,
                            tell.getLong("told"),
                            numbers.last(tell.getString("item")).toLong(),
                        )
                    }
                    "core" -> {
                        val shown = step.getJSONObject("row")
                        val overwrite =
                            numbers.mayOverwrite(
                                shown.getString("item"),
                                shown.getLong("told").toULong(),
                                composing = false,
                            )
                        assertEquals(id, step.getBoolean("overwrite"), overwrite)
                        if (overwrite) field = shown.getString("body")
                    }
                    else -> throw AssertionError("$id: a step by ${step.getString("by")}")
                }
                if (step.has("field")) assertEquals(id, step.getString("field"), field)
            }
            ran += id
        }
        assertTrue(ran.isNotEmpty())
        assertEquals(
            (0 until examples.length()).map { examples.getJSONObject(it).getString("id") },
            ran,
        )
    }

    // 項目の番号は、項目ごとに1から上がる。番号のない項目は0である。
    @Test
    fun theNumbersOfAnItemGoUpFromOne() {
        val numbers = ToldBodies()

        assertEquals(0uL, numbers.last("a"))
        assertEquals(1uL, numbers.next("a"))
        assertEquals(2uL, numbers.next("a"))
        assertEquals(1uL, numbers.next("b"))
        assertEquals(2uL, numbers.last("a"))
    }

    // 新しい項目の入力欄は、番号0の行の本文を取る。
    @Test
    fun aNewItemIsWrittenFromARowAtZero() {
        assertTrue(ToldBodies().mayOverwrite(row("new"), composing = false))
    }

    // 語を変換している間は、最後の番号の行でも、入力欄は行の本文を取らない。
    @Test
    fun aWordBeingComposedKeepsTheFieldAtTheLastNumber() {
        assertFalse(ToldBodies().mayOverwrite(row("a"), composing = true))
    }

    // 最後の番号より古い行では、入力欄は行の本文を取らない。最後の番号の行なら取る。
    @Test
    fun aRowBehindTheLastNumberKeepsTheField() {
        val numbers = ToldBodies()
        numbers.next("a")
        numbers.next("a")

        assertFalse(numbers.mayOverwrite(row("a", told = 1uL), composing = false))
        assertTrue(numbers.mayOverwrite(row("a", told = 2uL), composing = false))
    }

    // 行からいなくなった項目の番号は消える。残った項目の番号は残る。
    @Test
    fun theNumberOfAnItemThatLeftTheRowsGoes() {
        val numbers = ToldBodies()
        numbers.follow(listOf(row("a"), row("b")))
        numbers.next("a")
        numbers.next("b")

        numbers.follow(listOf(row("b", told = 1uL)))

        assertEquals(0uL, numbers.last("a"))
        assertEquals(1uL, numbers.last("b"))
    }

    // ほかのページを開くと、前のページの項目の番号は消える。
    @Test
    fun theNumbersGoWhenAnotherPageOpens() {
        val numbers = ToldBodies()
        numbers.follow(listOf(row("a")))
        numbers.next("a")

        numbers.follow(listOf(row("x"), row("y")))

        assertEquals(0uL, numbers.last("a"))
        assertEquals(0uL, numbers.last("x"))
    }

    // 項目のIDが変わると、番号は新しいIDに移る。
    @Test
    fun theNumberMovesToTheNewIdOfAnItem() {
        val numbers = ToldBodies()
        numbers.follow(listOf(row("a"), row("lost"), row("c")))
        numbers.next("lost")
        numbers.next("lost")

        numbers.follow(listOf(row("a"), row("made", told = 2uL), row("c")))

        assertEquals(0uL, numbers.last("lost"))
        assertEquals(2uL, numbers.last("made"))
    }

    // 消えた項目の場所に来た別の項目は、番号0から始まる。
    @Test
    fun anotherItemInThePlaceOfOneThatWentStartsAtZero() {
        val numbers = ToldBodies()
        numbers.follow(listOf(row("a"), row("b")))
        numbers.next("b")

        numbers.follow(listOf(row("a"), row("new")))

        assertEquals(0uL, numbers.last("new"))
        assertEquals(0uL, numbers.last("b"))
    }

    // 残った項目は、行の位置が変わっても番号を保つ。
    @Test
    fun anItemThatStaysKeepsItsNumber() {
        val numbers = ToldBodies()
        numbers.follow(listOf(row("a")))
        numbers.next("a")

        numbers.follow(listOf(row("new"), row("a", told = 1uL)))

        assertEquals(1uL, numbers.last("a"))
        assertEquals(0uL, numbers.last("new"))
    }
}
