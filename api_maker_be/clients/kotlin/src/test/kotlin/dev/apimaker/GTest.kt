// g : what a call sends and gives (plain JSON, the typed answers of dev.apimaker.am, AmErrors), streams, how the engine
// is found, and that dev.apimaker.am is the runner's library. A fake engine answers here (the HTTP server of the JDK) ;
// the last test runs calls on a real one, inside this process (AM_TEST_G_PROJECT, AM_ENGINE_LIBRARY).
package dev.apimaker

import com.sun.net.httpserver.HttpServer
import dev.apimaker.am.AmErrors
import dev.apimaker.am.Count
import dev.apimaker.am.ExecuteQuery
import dev.apimaker.am.GetAll
import dev.apimaker.am.Json
import dev.apimaker.am.Query
import dev.apimaker.am.Save
import java.io.File
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.util.Collections
import kotlin.io.path.createTempDirectory
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** A fake engine : `answer` gives a value (written as JSON), the lines of a stream (a list of texts) or a status and a text. */
private class Fake(answer: (String, List<Any?>) -> Any) : AutoCloseable {
    data class Asked(val call: String, val args: List<Any?>, val headers: Map<String, String>)

    val asked: MutableList<Asked> = Collections.synchronizedList(mutableListOf())
    private val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0)
    val url = "http://127.0.0.1:${server.address.port}"

    data class Status(val status: Int, val text: String)

    init {
        server.createContext("/") { exchange ->
            val call = exchange.requestURI.path.removePrefix("/am/v1/sys/")
            @Suppress("UNCHECKED_CAST")
            val args = Json.parse(exchange.requestBody.readAllBytes().decodeToString()) as List<Any?>
            asked += Asked(call, args, exchange.requestHeaders.entries.associate { it.key.lowercase() to it.value.first() })
            val (status, kind, text) = when (val said = answer(call, args)) {
                is List<*> -> Triple(200, "application/x-ndjson; charset=utf-8", said.joinToString("") { "$it\n" })
                is Status -> Triple(said.status, "text/html", said.text)
                else -> Triple(200, "application/json", Json.stringify(said))
            }
            val bytes = text.encodeToByteArray()
            exchange.responseHeaders.add("content-type", kind)
            exchange.sendResponseHeaders(status, bytes.size.toLong())
            exchange.responseBody.use { it.write(bytes) }
        }
        server.start()
    }

    override fun close() = server.stop(0)
}

class GTest {
    private val made = mutableListOf<AutoCloseable>()
    private val folders = mutableListOf<File>()

    @AfterTest
    fun cleanUp() {
        made.forEach { it.close() }
        folders.forEach { it.deleteRecursively() }
    }

    private fun fake(answer: (String, List<Any?>) -> Any) = Fake(answer).also { made += it }

    private fun ok(value: Any?) = mapOf("ok" to true, "value" to value)

    private fun folder(): File = createTempDirectory("am-g-kotlin-").toFile().also { folders += it }

    private fun remote(fake: Fake) = gWith(ApiMakerGOptions(fake.url, "sb_secret_test"), surroundings(emptyMap(), folder())).also { made += it }

    @Test
    fun nothingIsReachedBeforeTheFirstCallWhichPostsItsArguments() {
        val fake = fake { _, _ -> ok(listOf(mapOf("id" to 1, "name" to "pen"))) }
        val g = remote(fake)
        assertTrue(fake.asked.isEmpty())
        val rows = g.sys.db.gen.getAllGen(GetAll("supabase", "postgres", "public.products").limit(2).sort("-id"))
        assertEquals("pen", rows[0].getString("name"))
        val call = fake.asked[0]
        assertEquals("db.gen.getAllGen", call.call)
        assertEquals("""[{"instance":"supabase","database":"postgres","collection":"public.products","queryParams":{"limit":2,"sort":"-id"}}]""", Json.stringify(call.args))
        assertEquals("sb_secret_test", call.headers["apikey"])
        assertFalse("x-am-values" in call.headers, "plain JSON, the values of Java")
        assertFalse("authorization" in call.headers)
        g.sys.db.full.count(Count("i", "d", "c"))
        assertEquals("""{"${'$'}full":true}""", Json.stringify(fake.asked[1].args.last()))
        assertEquals(ApiMakerEngineInfo(fake.url, attached = false, inProcess = false), g.engine())
    }

    @Test
    fun aCallWhichFailsThrowsItsErrors() {
        val fake = fake { call, _ ->
            if (call == "db.getAll") {
                mapOf("ok" to false, "errors" to listOf(mapOf("code" to 400, "message" to "Schema is not defined for this collection 'x'.")))
            } else {
                Fake.Status(404, "<html>Not Found</html>")
            }
        }
        val g = remote(fake)
        var refused = assertFailsWith<AmErrors> { g.sys.db.getAll(GetAll("supabase", "postgres", "x")) }
        assertEquals(400, refused.code)
        assertTrue("Schema is not defined" in refused.message!!)
        refused = assertFailsWith<AmErrors> { g.sys.cache.getKey("k") }
        assertEquals(404, refused.code)
        assertTrue("it needs API Maker 4.7 or newer" in refused.message!!)
        val port = ServerSocket(0).use { it.localPort }
        val gone = gWith(ApiMakerGOptions("http://127.0.0.1:$port", "k"), surroundings(emptyMap(), folder()))
        refused = assertFailsWith<AmErrors> { gone.sys.cache.getKey("k") }
        assertEquals(503, refused.code)
        assertTrue("did not answer" in refused.message!!)
    }

    private fun streamFake() = fake { _, args ->
        when ((args[0] as Map<*, *>)["case"]) {
            "rows" -> listOf("""{"rows":[{"id":1},{"id":2}]}""", """{"to":3,"rows":[{"id":3}]}""", """{"done":{"ok":true,"value":null}}""")
            "refused" -> mapOf("ok" to false, "errors" to listOf(mapOf("code" to 404, "message" to "No table")))
            "broke" -> listOf("""{"rows":[{"id":1}]}""", """{"done":{"ok":false,"errors":[{"code":500,"message":"The connection broke"}]}}""")
            "many" -> (0 until 100).map { """{"rows":[{"id":$it}]}""" } + """{"done":{"ok":true}}"""
            else -> listOf("""{"rows":[{"id":1}]}""")
        }
    }

    @Test
    fun theRowsOfAStreamReachTheFunctionOneByOne() {
        val fake = streamFake()
        val g = remote(fake)
        val seen = mutableListOf<Long>()
        g.sys.db.gen.queryByStreamGen(Query("i", "d", "c").with("case", "rows")) { row -> seen += row.getLong("id") }
        assertEquals(listOf(1L, 2L, 3L), seen)
        assertEquals("db.gen.queryByStreamGen", fake.asked[0].call)
        assertEquals(1, fake.asked[0].args.size, "the function stays here")
    }

    @Test
    fun aStreamWhichFailsThrowsItsErrorsAndWhatTheFunctionThrowsEndsIt() {
        val g = remote(streamFake())
        var refused = assertFailsWith<AmErrors> { g.sys.db.getAllByStream(GetAll("i", "d", "c").with("case", "refused")) { } }
        assertEquals("No table", refused.message)
        var seen = 0
        refused = assertFailsWith<AmErrors> { g.sys.db.queryByStream(Query("i", "d", "c").with("case", "broke")) { seen++ } }
        assertEquals("The connection broke" to 1, refused.message to seen)
        refused = assertFailsWith<AmErrors> { g.sys.db.getAllByStream(GetAll("i", "d", "c").with("case", "cut")) { } }
        assertTrue("stopped before the end of the rows" in refused.message!!)
        var taken = 0
        assertFailsWith<IllegalStateException> {
            g.sys.db.gen.getAllByStreamGen(GetAll("i", "d", "c").with("case", "many")) { row ->
                taken++
                check(row.getLong("id") != 2L) { "enough" }
            }
        }
        assertEquals(3, taken)
    }

    /** An app with an api_maker folder. */
    private fun app(): File {
        val root = folder()
        File(root, "api_maker").mkdirs()
        File(root, "api_maker/config.toml").writeText("[project]\nname = \"demo\"\n")
        return root
    }

    @Test
    fun theEngineOfTheFolderRunsInThisProcessWithoutItsLibraryTheCallSaysWhereItLooks() {
        org.junit.jupiter.api.Assumptions.assumeFalse(Engines.libraryLoaded, "the library of the engine is loaded in this JVM already : it is loaded once")
        val root = app()
        val nowhere = File(root, "nowhere/${Engines.libraryFile}").path
        val refused = assertFailsWith<AmErrors> { gWith(ApiMakerGOptions(), surroundings(mapOf("AM_ENGINE_LIBRARY" to nowhere), root)).sys.cache.getKey("k") }
        assertEquals(503, refused.code)
        assertTrue("nowhere" in refused.message!!, refused.message)
        val local = mapOf("AM_ENGINE_LIBRARY" to nowhere, "SUPABASE_URL" to "http://localhost:54321", "SUPABASE_SECRET_KEY" to "sb_secret_env")
        val again = assertFailsWith<AmErrors> { gWith(ApiMakerGOptions(), surroundings(local, root)).sys.cache.getKey("k") }
        assertTrue("AM_ENGINE_LIBRARY" in again.message!!, "a local URL is the folder's too")
    }

    @Test
    fun aUrlOfAnotherMachineAndRemoteModeGoOverHttpWithTheSecretKey() {
        val fake = fake { _, _ -> ok("2") }
        val root = app()
        val variables = mapOf(
            "AM_ENGINE_LIBRARY" to File(root, "nowhere/${Engines.libraryFile}").path,
            "SUPABASE_URL" to "http://localhost:54321",
            "SUPABASE_SECRET_KEY" to "sb_secret_env",
        )
        val remote = gWith(ApiMakerGOptions(url = fake.url, engine = "remote"), surroundings(variables, root))
        assertEquals("2", remote.sys.cache.getKey("k"))
        assertEquals("sb_secret_env", fake.asked.last().headers["apikey"])
        assertEquals(ApiMakerEngineInfo(fake.url, attached = false, inProcess = false), remote.engine())
        gWith(ApiMakerGOptions(), surroundings(mapOf("SUPABASE_URL" to fake.url, "SUPABASE_SERVICE_ROLE_KEY" to "eyJ.role"), folder())).sys.cache.getKey("k")
        assertEquals("eyJ.role", fake.asked.last().headers["apikey"], "no folder : the URL, with the legacy key")
    }

    @Test
    fun noEngineNoKeyOrApiMakerOffSayWhatToDo() {
        val empty = folder()
        for ((options, said) in listOf(
            ApiMakerGOptions() to "No engine for g",
            ApiMakerGOptions(engine = "local") to "No api_maker folder",
            ApiMakerGOptions(url = "https://api.example.com") to "No secret key",
            ApiMakerGOptions(engine = "cloud") to "not \"cloud\"",
        )) {
            val refused = assertFailsWith<AmErrors> { gWith(options, surroundings(emptyMap(), empty)).sys.cache.getKey("k") }
            assertTrue(said in refused.message!!, "$said : ${refused.message}")
        }
        val off = assertFailsWith<AmErrors> { gWith(ApiMakerGOptions("http://127.0.0.1:9", "k"), surroundings(mapOf("API_MAKER" to "off"), empty)).sys.cache.getKey("k") }
        assertTrue("API_MAKER=off" in off.message!!)
    }

    @Test
    fun theLibraryOfGMakesTheCallsOfTheRunner() {
        var folder = File(".").absoluteFile
        while (!File(folder, "g_library.py").isFile) folder = folder.parentFile
        // Every call of g.sys of the runner of JavaScript, and no other (clients/g_library.py).
        val check = ProcessBuilder("python3", "g_library.py", "check").directory(folder).redirectErrorStream(true).start()
        val said = check.inputStream.bufferedReader().readText()
        assertEquals(0, check.waitFor(), said)
        val classes = File(folder, "kotlin/src/main/java/dev/apimaker/am").listFiles { file -> file.name.endsWith(".java") }!!
        assertTrue(classes.size > 30, "the classes of the library")
        for (file in classes) {
            assertTrue("\npackage dev.apimaker.am;\n" in "\n" + file.readText(), "${file.name} is in the package dev.apimaker.am")
        }
    }

    @Test
    fun liveCallsOfARealEngine() {
        val project = System.getenv("AM_TEST_G_PROJECT") ?: return
        ApiMakerG.create(ApiMakerGOptions(project = project, engine = "local")).use { g ->
            val table = "public.am_g_live_kotlin"
            val sql = { text: String -> g.sys.system.executeQuery(ExecuteQuery("supabase", mapOf("text" to text, "values" to emptyList<Any>())).database("postgres")) }
            sql("drop table if exists $table")
            sql("create table $table (id bigint generated always as identity primary key, name text not null, qty integer not null default 0)")
            try {
                val saved = g.sys.db.gen.saveSingleOrMultipleGen(Save("supabase", "postgres", table, listOf(mapOf("name" to "pen", "qty" to 2), mapOf("name" to "ink", "qty" to 5))))
                assertEquals(2, saved.rows().size)
                val rows = g.sys.db.gen.getAllGen(GetAll("supabase", "postgres", table).find(mapOf("qty" to mapOf("\$gte" to 2))).sort("name"))
                assertEquals(listOf("ink", "pen"), rows.map { it.getString("name") })
                assertEquals(400, assertFailsWith<AmErrors> { g.sys.db.getAll(GetAll("supabase", "postgres", table)) }.code)
                sql("insert into $table (name, qty) select 'row ' || n, n from generate_series(1, 2500) n")
                var seen = 0
                g.sys.db.gen.getAllByStreamGen(GetAll("supabase", "postgres", table)) { seen++ }
                assertEquals(2502, seen)
                g.sys.cache.setKey("am-g-live-kotlin", "kept", 60)
                assertEquals("kept", g.sys.cache.getKey("am-g-live-kotlin"))
                assertTrue(g.sys.cache.removeKey("am-g-live-kotlin"))
                assertNull(g.sys.cache.getKey("am-g-live-kotlin"))
                assertTrue(g.engine().inProcess)
            } finally {
                sql("drop table if exists $table")
            }
        }
    }
}
