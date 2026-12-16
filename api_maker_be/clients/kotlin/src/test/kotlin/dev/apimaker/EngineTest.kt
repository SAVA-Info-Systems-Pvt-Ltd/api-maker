// The decisions of every adapter (clients/spec/cases.json), against a fake engine program which says how it was called
// and describes an engine. The JVM cannot change its own environment or current folder : each case gives the engine
// its own (Surroundings), as the variables and the folder of an app would be.
package dev.apimaker

import java.io.File
import kotlin.io.path.createTempDirectory
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertContains
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.jupiter.api.Timeout
import org.junit.jupiter.api.condition.DisabledOnOs
import org.junit.jupiter.api.condition.OS

class EngineTest {
    private val made = mutableListOf<File>()

    @AfterTest
    fun cleanUp() = made.forEach { it.deleteRecursively() }

    private val cases: JsonObject by lazy {
        var folder = File(System.getProperty("user.dir")).canonicalFile
        while (!File(folder, "spec/cases.json").isFile) folder = folder.parentFile
        Json.parseToJsonElement(File(folder, "spec/cases.json").readText()).jsonObject
    }

    private fun root(): File = createTempDirectory("am-kotlin-").toFile().also { made += it }

    private fun executable(file: File, text: String): File {
        file.parentFile.mkdirs()
        file.writeText(text)
        check(file.setExecutable(true))
        return file
    }

    /** A fake engine in root : it writes how it was called in root/called, and prints what an engine prints. */
    private fun fakeEngine(root: File, printed: String): File =
        executable(File(root, "api_maker_be"), "#!/bin/sh\necho \"\$*\" > \"${root.path}/called\"\nprintf '%s' '${printed.replace("'", "'\\''")}'\n")

    private fun called(root: File): String = File(root, "called").takeIf { it.isFile }?.readText()?.trim() ?: ""

    private fun project(folder: File) {
        folder.mkdirs()
        File(folder, "config.toml").writeText("[project]\nname = \"demo\"\n")
    }

    @Test
    fun localUrlsAreTheOnesOfThisMachine() {
        cases["local"]!!.jsonArray.forEach { assertTrue(ApiMakerEngine.isLocal(it.jsonPrimitive.content), it.toString()) }
        cases["notLocal"]!!.jsonArray.forEach { assertFalse(ApiMakerEngine.isLocal(it.jsonPrimitive.content), it.toString()) }
    }

    @Test
    fun aDescriptionIsReadAfterWhatCameFirst() {
        val description = cases["description"]!!.jsonObject
        val engine = ApiMakerEngine.describe(description["printed"]!!.jsonPrimitive.content)
        assertEquals(description["api"]!!.jsonPrimitive.content, engine["api"]!!.jsonPrimitive.content)
        assertEquals(7, engine["pid"]!!.jsonPrimitive.int)
        assertEquals("sb_publishable_x", engine["keys"]!!.jsonObject["publishable"]!!.jsonPrimitive.content)
        val nothing = assertFailsWith<IllegalStateException> { ApiMakerEngine.describe("nothing") }
        assertContains(nothing.message!!, "nothing")
    }

    @Test
    @DisabledOnOs(OS.WINDOWS, disabledReason = "the fake engine is a shell script")
    fun everyDecisionOfTheSpec() {
        val description = cases["description"]!!.jsonObject
        val printed = description["printed"]!!.jsonPrimitive.content
        val api = description["api"]!!.jsonPrimitive.content
        cases["engineUrl"]!!.jsonArray.map { it.jsonObject }.forEach { case ->
            val name = case["name"]!!.jsonPrimitive.content
            val root = root()
            val named = case["folder"]!!.jsonPrimitive
            val folder = when {
                named.isString -> File(root, named.content)
                named.booleanOrNull == true -> File(root, "api_maker")
                else -> null
            }
            folder?.let(::project)
            fun rooted(value: String) = value.replace("<root>", root.path)
            val variables = mutableMapOf("AM_ENGINE_PATH" to fakeEngine(root, printed).path)
            case["env"]!!.jsonObject.forEach { (key, value) -> variables[key] = rooted(value.jsonPrimitive.content) }
            val options = case["options"]!!.jsonObject
            fun text(key: String) = options[key]?.jsonPrimitive?.contentOrNull?.let(::rooted)
            val got = ApiMakerEngine.engineUrl(
                case["url"]!!.jsonPrimitive.content,
                ApiMakerOptions(text("engine") ?: "auto", text("project")),
                Surroundings(variables::get, root),
            )
            if (case["attaches"]!!.jsonPrimitive.boolean) {
                assertEquals(api, got, "$name : the engine's address")
                assertEquals("project attach --json --dir=${folder!!.canonicalPath}", called(root), name)
            } else {
                assertEquals(case["url"]!!.jsonPrimitive.content, got, "$name : the URL as it is")
                assertEquals("", called(root), "$name : nothing is started")
            }
        }
    }

    @Test
    @DisabledOnOs(OS.WINDOWS, disabledReason = "the names of the programs differ on Windows")
    fun theEngineIsFoundInItsOrder() {
        cases["engineCommand"]!!.jsonArray.map { it.jsonObject }.forEach { case ->
            val name = case["name"]!!.jsonPrimitive.content
            val root = root()
            val path = File(root, "bin").apply { mkdirs() }
            case["onPath"]!!.jsonArray.forEach { executable(File(path, it.jsonPrimitive.content), "#!/bin/sh\nexit 0\n") }
            val named = File(root, "named/api_maker_be").path
            val variables = mutableMapOf("PATH" to path.path)
            if (case["named"]!!.jsonPrimitive.boolean) variables["AM_ENGINE_PATH"] = named
            val around = Surroundings(variables::get, root)
            val command = case["command"]!!
            if (command is JsonNull) {
                val none = assertFailsWith<IllegalStateException>(name) { ApiMakerEngine.engineCommand(around) }
                assertContains(none.message!!, "engine is not found")
                assertContains(none.message!!, "AM_ENGINE_PATH")
                // The engine package of names.json (clients/names.py writes Names.kt) : how the person adds it.
                assertContains(none.message!!, "npm install ${Names.ENGINE_PACKAGE}")
            } else {
                val expected = command.jsonArray.map { it.jsonPrimitive.content.replace("<named>", named).replace("<path>", path.path) }
                assertEquals(expected, ApiMakerEngine.engineCommand(around), name)
            }
        }
    }

    @Test
    @Timeout(value = 60, threadMode = Timeout.ThreadMode.SEPARATE_THREAD)
    @DisabledOnOs(OS.WINDOWS, disabledReason = "the fake engine is a shell script")
    fun anEngineWhichFailsSaysWhy() {
        val root = root()
        // More than a pipe holds goes to the errors first : the engine is never left waiting for its reader.
        val program = executable(
            File(root, "api_maker_be"),
            "#!/bin/sh\nhead -c 200000 /dev/zero | tr '\\0' 'x' >&2\necho >&2\necho 'the port is taken' >&2\nexit 3\n",
        )
        val failed = assertFailsWith<IllegalStateException> {
            ApiMakerEngine.attach(root, Surroundings(mapOf("AM_ENGINE_PATH" to program.path)::get, root))
        }
        assertTrue(failed.message!!.startsWith("The engine could not be attached"), failed.message!!.take(80))
        assertTrue(failed.message!!.endsWith("the port is taken"), failed.message!!.takeLast(80))
    }

    @Test
    @DisabledOnOs(OS.WINDOWS, disabledReason = "the fake engine is a shell script")
    fun theClientOfSupabaseIsGivenTheEnginesAddress() {
        val root = root()
        val description = cases["description"]!!.jsonObject
        project(File(root, "api_maker"))
        val variables = mapOf("AM_ENGINE_PATH" to fakeEngine(root, description["printed"]!!.jsonPrimitive.content).path)

        val client = createApiMakerClient("http://127.0.0.1:54321", "sb_publishable_x", ApiMakerOptions(), Surroundings(variables::get, root)) {}
        assertEquals(description["api"]!!.jsonPrimitive.content, client.supabaseHttpUrl)
        assertEquals("sb_publishable_x", client.supabaseKey)

        File(root, "called").delete()
        val off = Surroundings((variables + ("API_MAKER" to "off"))::get, root)
        val plain = createApiMakerClient("http://127.0.0.1:54321", "sb_publishable_x", ApiMakerOptions(), off) {}
        assertEquals("http://127.0.0.1:54321", plain.supabaseHttpUrl)
        assertEquals("", called(root))
    }
}
