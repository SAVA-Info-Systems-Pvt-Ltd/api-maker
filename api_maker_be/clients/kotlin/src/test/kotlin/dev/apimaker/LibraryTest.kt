// The engine of a real project inside the JVM of the tests, as an app runs it : an HttpClient of Ktor on its engine (the
// one supabase-kt is given : REST, Storage, Auth), the socket of Realtime through Ktor's own plugin of web sockets, g,
// many requests at once, and nothing of it on the network.
//
//     AM_TEST_LIBRARY_PROJECT=/path/to/api_maker AM_ENGINE_LIBRARY=/path/to/libam_engine.dylib ./gradlew test
//
// The project's migrations made public.notes (id, text, created_at ; readable by anyone ; in the publication of
// Realtime), as crates/am-library/tests/live.rs says.
package dev.apimaker

import dev.apimaker.am.AmErrors
import dev.apimaker.am.GetAll
import io.ktor.client.HttpClient
import io.ktor.client.plugins.websocket.WebSockets
import io.ktor.client.plugins.websocket.webSocketSession
import io.ktor.client.request.delete
import io.ktor.client.request.get
import io.ktor.client.request.header
import io.ktor.client.request.post
import io.ktor.client.request.setBody
import io.ktor.client.statement.bodyAsText
import io.ktor.http.ContentType
import io.ktor.http.contentType
import io.ktor.websocket.Frame
import io.ktor.websocket.close
import io.ktor.websocket.readText
import java.io.File
import java.net.ProxySelector
import java.time.Duration
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertSame
import kotlin.test.assertTrue
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.jupiter.api.Assumptions.assumeTrue

class LibraryTest {
    @Test
    fun theHeadOfARequestIsWrittenAsTheLibraryReadsIt() {
        val head = writeHead("POST", "/rest/v1/notes?select=*", listOf("apikey" to "k"))
        val buffer = java.nio.ByteBuffer.wrap(head).order(java.nio.ByteOrder.LITTLE_ENDIAN)
        assertEquals(4, buffer.getInt(0))
        assertEquals("POST", head.copyOfRange(4, 8).decodeToString())
        assertEquals(23, buffer.getInt(8))
        assertEquals(1, buffer.getInt(35))
        assertEquals(0, java.nio.ByteBuffer.wrap(writeHead("GET", "/x", emptyList())).order(java.nio.ByteOrder.LITTLE_ENDIAN).getInt(13))
    }

    @Test
    fun theEngineOfAProjectInThisProcess() {
        val project = System.getenv("AM_TEST_LIBRARY_PROJECT")
        assumeTrue(!project.isNullOrEmpty() && !System.getenv("AM_ENGINE_LIBRARY").isNullOrEmpty(), "AM_TEST_LIBRARY_PROJECT and AM_ENGINE_LIBRARY name no project and library")
        val folder = File(project!!).canonicalFile
        val network = ProxySelector.getDefault()
        // Every client of the network goes through a proxy which answers nothing while the test runs.
        ProxySelector.setDefault(ProxySelector.of(java.net.InetSocketAddress("127.0.0.1", 9)))
        try {
            val engine = ApiMakerEngine.open(folder)
            assertSame(engine, ApiMakerEngine.open(folder))
            assertFailsWith<IllegalStateException> { ApiMakerEngine.open(folder, ApiMakerEngineOptions(listen = true)) }
            assertTrue(engine.waitFor(Duration.ofMinutes(5)))
            val keys = engine.describe()["keys"]!!.jsonObject
            val service = keys["service_role"]!!.jsonPrimitive.content
            val anon = keys["anon"]!!.jsonPrimitive.content

            val http = HttpClient(engine.ktorEngine()) { install(WebSockets) }
            runBlocking {
                val text = "from kotlin ${ProcessHandle.current().pid()} ${System.nanoTime()}"
                val inserted = http.post("http://127.0.0.1:54321/rest/v1/notes") {
                    header("apikey", service)
                    header("authorization", "Bearer $service")
                    header("prefer", "return=representation")
                    contentType(ContentType.Application.Json)
                    setBody("""{"text":"$text"}""")
                }
                assertEquals(201, inserted.status.value, inserted.bodyAsText())
                val id = (Json.parseToJsonElement(inserted.bodyAsText()) as JsonArray)[0].jsonObject["id"]!!.jsonPrimitive.content
                val read = http.get("http://127.0.0.1:54321/rest/v1/notes?select=text&id=eq.$id") { header("apikey", anon) }
                assertTrue(read.bodyAsText().contains(text))
                // Without a key a local project answers as anybody (anon), as a local Supabase does ; a wrong key is refused.
                assertEquals(200, http.get("http://127.0.0.1:54321/rest/v1/notes?select=text&limit=1").status.value)
                assertEquals(401, http.get("http://127.0.0.1:54321/rest/v1/notes") { header("apikey", "not-a-key") }.status.value)

                val bucket = "kotlin-library-${ProcessHandle.current().pid()}"
                val made = http.post("http://127.0.0.1:54321/storage/v1/bucket") {
                    header("authorization", "Bearer $service")
                    contentType(ContentType.Application.Json)
                    setBody("""{"name":"$bucket"}""")
                }
                assertEquals(200, made.status.value, made.bodyAsText())
                val up = http.post("http://127.0.0.1:54321/storage/v1/object/$bucket/a.txt") {
                    header("authorization", "Bearer $service")
                    contentType(ContentType.Text.Plain)
                    setBody("hello, engine")
                }
                assertEquals(200, up.status.value, up.bodyAsText())
                assertEquals("hello, engine", http.get("http://127.0.0.1:54321/storage/v1/object/$bucket/a.txt") { header("authorization", "Bearer $service") }.bodyAsText())
                http.delete("http://127.0.0.1:54321/storage/v1/object/$bucket") {
                    header("authorization", "Bearer $service")
                    contentType(ContentType.Application.Json)
                    setBody("""{"prefixes":["a.txt"]}""")
                }
                http.delete("http://127.0.0.1:54321/storage/v1/bucket/$bucket") { header("authorization", "Bearer $service") }

                // Realtime : Ktor's plugin of web sockets on the engine's socket, a change of the table reaches it.
                val socket = http.webSocketSession("ws://127.0.0.1:54321/realtime/v1/websocket?apikey=$service&vsn=1.0.0")
                socket.send(Frame.Text("""{"topic":"realtime:notes","event":"phx_join","ref":"1","join_ref":"1","payload":{"config":{"postgres_changes":[{"event":"INSERT","schema":"public","table":"notes"}]},"access_token":"$service"}}"""))
                val replied = withTimeoutOrNull(30_000) { (socket.incoming.receive() as Frame.Text).readText() }
                assertTrue(replied!!.contains("phx_reply"), replied)
                var heard: String? = null
                // The feed of the database may still be held by a process of an earlier run which ended without closing its engine.
                for (tries in 0 until 140) {
                    if (heard != null) break
                    http.post("http://127.0.0.1:54321/rest/v1/notes") {
                        header("apikey", service)
                        contentType(ContentType.Application.Json)
                        setBody("""{"text":"kotlin realtime $tries"}""")
                    }
                    while (heard == null) {
                        val frame = withTimeoutOrNull(500) { socket.incoming.receive() } ?: break
                        val said = (frame as? Frame.Text)?.readText() ?: continue
                        if (said.contains("\"event\":\"postgres_changes\"")) heard = said
                    }
                }
                assertTrue(heard!!.contains("kotlin realtime"), heard)
                socket.close()

                // Many requests at once.
                val statuses = (0 until 200).map { async { http.get("http://127.0.0.1:54321/rest/v1/notes?select=id&limit=1") { header("apikey", service) }.status.value } }.awaitAll()
                assertTrue(statuses.all { it == 200 }, statuses.toString())
                http.delete("http://127.0.0.1:54321/rest/v1/notes?id=eq.$id") { header("apikey", service) }
            }
            http.close()

            // supabase-kt : its client of Ktor runs on the engine of this process.
            val supabase = createApiMakerClient("http://127.0.0.1:54321", service, ApiMakerOptions(project = folder.path)) {}
            val answer = runBlocking { supabase.httpClient.get("http://127.0.0.1:54321/rest/v1/notes?select=id&limit=1") { header("apikey", service) } }
            assertEquals(200, answer.status.value)

            // g : the same engine, its calls made by the library.
            ApiMakerG.create(ApiMakerGOptions(project = folder.path, engine = "local")).use { g ->
                val rows = g.sys.db.gen.getAllGen(GetAll("supabase", "postgres", "public.notes"))
                assertTrue(rows.isNotEmpty())
                var streamed = 0
                g.sys.db.gen.getAllByStreamGen(GetAll("supabase", "postgres", "public.notes")) { streamed++ }
                assertEquals(rows.size, streamed)
                assertFailsWith<AmErrors> { g.sys.db.gen.getAllGen(GetAll("supabase", "postgres", "public.no_such_table")) }
                assertTrue(g.engine().inProcess)
            }
            assertTrue(engine.describe().containsKey("keys"))
        } finally {
            ProxySelector.setDefault(network)
        }
    }
}
