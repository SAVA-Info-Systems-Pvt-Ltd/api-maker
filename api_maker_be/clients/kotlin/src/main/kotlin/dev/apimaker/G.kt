// g in the app : g.sys of the code of API Maker (custom APIs, hooks, schedulers), called from the app's own process.
// The same calls and the same answers as in a custom API, what each call takes a class of Java or Kotlin.
//
//     val g = ApiMakerG.create()
//     val notes = g.sys.db.gen.getAllGen(GetAll("supabase", "postgres", "public.notes").limit(10))
//
//     ApiMakerG g = ApiMakerG.create();                                       // Java
//     List<JsonObject> notes = g.sys.db.gen.getAllGen(new GetAll("supabase", "postgres", "public.notes").limit(10));
//
// Each call is made by the engine for the project's account, as its code makes it, so g belongs to code which runs on a
// server. Nothing is reached until the first call, which finds the engine : with a local URL, or none, the engine of
// ./api_maker runs inside this process (ApiMakerEngine.open) and each call is a call of its library, never HTTP, with
// no key ; url and key (or SUPABASE_URL, and SUPABASE_SECRET_KEY or SUPABASE_SERVICE_ROLE_KEY) name an engine of another
// machine, reached over HTTP (POST <engine>/am/v1/sys/<call>, the arguments as a list of JSON : clients/spec/README.md).
// A call blocks its thread until it is answered, and throws AmErrors when it fails. dev.apimaker.am holds the calls with
// their types, written from types.ts (clients/g_library.py checks them).
package dev.apimaker

import dev.apimaker.am.AmErrors
import dev.apimaker.am.G as CodeG
import dev.apimaker.am.Json as AmJson
import dev.apimaker.am.JsonObject as AmObject
import dev.apimaker.am.Run
import dev.apimaker.am.Sys
import java.io.File
import java.net.URI
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse
import java.time.Duration

/**
 * Where g finds its engine, when the defaults do not fit : `url` (default SUPABASE_URL ; a local one, or none, runs the
 * engine of the api_maker folder inside this process), `key` (the secret key of an engine reached by its URL : default
 * SUPABASE_SECRET_KEY, else SUPABASE_SERVICE_ROLE_KEY), `engine` (auto, local, remote or off), `project` (default
 * ./api_maker, or API_MAKER_PROJECT), `headers` sent with every call to an engine of another machine, `listen` (the
 * engine in this process opens the ports of the project too : one process of a machine may).
 */
data class ApiMakerGOptions @JvmOverloads constructor(
    val url: String? = null,
    val key: String? = null,
    val engine: String = "auto",
    val project: String? = null,
    val headers: Map<String, String> = emptyMap(),
    val listen: Boolean = false,
)

/** The engine the calls go to : `inProcess` when it is the engine of the folder inside this process (`api` is empty then). */
data class ApiMakerEngineInfo(val api: String, val attached: Boolean, val inProcess: Boolean)

/** g.logger of the app : the parts of a line on the standard output, an object as JSON. */
class ApiMakerLogger {
    private fun write(parts: Array<out Any?>) =
        println(parts.joinToString(" ") { part -> if (part is Map<*, *> || part is List<*>) AmJson.stringify(part) else part.toString() })

    /** Writes a line. */
    fun log(vararg parts: Any?) = write(parts)

    /** Writes a line. */
    fun debug(vararg parts: Any?) = write(parts)

    /** Writes a line. */
    fun info(vararg parts: Any?) = write(parts)

    /** Writes a line. */
    fun warn(vararg parts: Any?) = write(parts)

    /** Writes a line. */
    fun error(vararg parts: Any?) = write(parts)
}

/** g of the app : what the code of API Maker gets, but the request and the answer, which the app has its own of. One for the app : its calls may be made from any thread. */
class ApiMakerG internal constructor(options: ApiMakerGOptions, around: Surroundings) : AutoCloseable {
    private val wire = Wire(options, around)

    /** The calls of the code of API Maker : `g.sys.db` (and `g.sys.db.gen`, `g.sys.db.full`), `g.sys.system`, `g.sys.cache`. */
    @JvmField
    val sys: Sys = CodeG(Run(null, LinkedHashMap(), LinkedHashMap(), wire::call)).sys

    /** Lines on the standard output, under the names of the logger of the code of API Maker. */
    @JvmField
    val logger = ApiMakerLogger()

    /** The engine the calls go to, found at the first call. */
    fun engine(): ApiMakerEngineInfo = wire.engine().let { ApiMakerEngineInfo(it.api, it.attached, it.here != null) }

    /** Lets go of the connections kept to the engine. */
    override fun close() = wire.close()

    companion object {
        /** g for the app : nothing is reached until the first call. */
        @JvmStatic
        @JvmOverloads
        fun create(options: ApiMakerGOptions = ApiMakerGOptions()): ApiMakerG = ApiMakerG(options, Surroundings.ofTheProcess())
    }
}

private data class Found(val api: String, val key: String, val attached: Boolean, val here: ApiMakerEngine? = null)

/** The calls of one g : the engine found at the first call. */
private class Wire(private val options: ApiMakerGOptions, private val around: Surroundings) : AutoCloseable {
    private val http: HttpClient = HttpClient.newBuilder().connectTimeout(Duration.ofSeconds(30)).build()
    @Volatile
    private var found: Found? = null

    override fun close() {
        // The HttpClient of Java 21 is closed ; the one of Java 17 lets its connections go by itself.
        (http as? AutoCloseable)?.close()
    }

    private fun failure(code: Int, message: String) = AmErrors(message, code)

    @Synchronized
    fun engine(): Found = found ?: find().also { found = it }

    /** Where the calls go : the decisions of ApiMakerEngine.localFolder, and API_MAKER=off, which has no g. */
    private fun find(): Found {
        val mode = options.engine
        if (mode !in setOf("auto", "local", "remote", "off")) throw failure(500, "engine is \"auto\", \"local\", \"remote\" or \"off\" : not \"$mode\"")
        val variable = { name: String -> around.variable(name)?.takeIf { it.isNotEmpty() } }
        if (variable("API_MAKER") == "off" || mode == "off") throw failure(503, "API_MAKER=off : the app runs on Supabase, which has no g. g calls the API Maker engine.")
        val url = options.url ?: variable("SUPABASE_URL")
        val key = options.key ?: variable("SUPABASE_SECRET_KEY") ?: variable("SUPABASE_SERVICE_ROLE_KEY")
        if (mode == "local" || (mode == "auto" && (url == null || ApiMakerEngine.isLocal(url)))) {
            val folder = ApiMakerEngine.projectFolder(options.project, around)
            if (folder != null) {
                val engine = try {
                    Engines.open(folder, ApiMakerEngineOptions(listen = options.listen), around)
                } catch (error: IllegalStateException) {
                    throw failure(503, error.message ?: "The engine could not run in this process.")
                } catch (error: UnsatisfiedLinkError) {
                    throw failure(503, error.message ?: "The engine could not run in this process.")
                }
                return Found("", "", true, engine)
            }
            if (mode == "local") throw failure(500, "No api_maker folder with a config.toml in ${around.folder.path} : `npx api-maker init` makes one.")
        }
        if (url == null) throw failure(500, "No engine for g : run it next to an api_maker folder, or give url and key (or SUPABASE_URL and SUPABASE_SECRET_KEY).")
        if (key == null) throw failure(401, "No secret key for g : give key (or SUPABASE_SECRET_KEY, SUPABASE_SERVICE_ROLE_KEY). g makes the calls of the project's code, the secret key opens them.")
        return Found(url.trimEnd('/'), key, false)
    }

    /** Posts a call to an engine of another machine. */
    private fun <T> send(engine: Found, api: String, body: String, handler: HttpResponse.BodyHandler<T>): HttpResponse<T> {
        val request = HttpRequest.newBuilder(URI.create("${engine.api}/am/v1/sys/$api"))
            .timeout(Duration.ofMinutes(10))
            .header("content-type", "application/json")
            .apply { options.headers.forEach { (name, value) -> header(name, value) } }
            .header("apikey", engine.key)
            .POST(HttpRequest.BodyPublishers.ofString(body))
            .build()
        try {
            return http.send(request, handler)
        } catch (error: java.io.IOException) {
            throw failure(503, "The engine at ${engine.api} did not answer : $error")
        }
    }

    /** What the engine of this process answered a call : `{"ok": …}` as it wrote it, or an answer which says why it is none. */
    @Suppress("UNCHECKED_CAST")
    private fun saidHere(answer: ApiMakerAnswer): Map<String, Any?> {
        val said = try {
            AmJson.parse(answer.text())
        } catch (_: RuntimeException) {
            null
        }
        if (said is Map<*, *> && said["ok"] is Boolean) return said as Map<String, Any?>
        return failed(if (answer.status >= 400) answer.status else 502, "The engine answered ${answer.status} : ${answer.text().take(200)}")
    }

    /** A call of the engine of this process which hands its rows over : its lines taken one at a time. */
    private fun streamHere(engine: ApiMakerEngine, api: String, body: String, each: dev.apimaker.am.Rows): Map<String, Any?> {
        val answer = engine.sys(api, body)
        val stream = answer.stream ?: return saidHere(answer)
        try {
            while (true) {
                val piece = engine.next(stream)
                if (piece.kind != ApiMakerPiece.DATA) return failed(502, "The engine stopped before the end of the rows of $api.")
                val said = AmJson.parse(piece.data.decodeToString()) as? Map<*, *> ?: continue
                if (said.containsKey("done")) {
                    @Suppress("UNCHECKED_CAST")
                    return said["done"] as? Map<String, Any?> ?: failed(502, "The engine said nothing of the end of $api.")
                }
                (said["rows"] as? List<*>)?.forEach { row -> each.take(AmObject.from(row)) }
            }
        } finally {
            // What the function throws ends the call : the engine stops reading the rows. The last line ended it already.
            engine.drop(stream)
        }
    }

    /** What a whole answer says : `{"ok": …}` as the engine wrote it, or an answer which says why it is none. */
    @Suppress("UNCHECKED_CAST")
    private fun whole(status: Int, text: String, engine: Found): Map<String, Any?> {
        val said = try {
            AmJson.parse(text)
        } catch (_: RuntimeException) {
            null
        }
        if (said is Map<*, *> && said["ok"] is Boolean) return said as Map<String, Any?>
        val why = if (status == 404) {
            "The engine at ${engine.api} does not answer the calls of g (HTTP 404) : it needs API Maker 4.7 or newer, in project mode."
        } else {
            "The engine at ${engine.api} answered HTTP $status : ${text.take(200)}"
        }
        return failed(if (status >= 400) status else 502, why)
    }

    private fun failed(code: Int, message: String): Map<String, Any?> = mapOf("ok" to false, "errors" to listOf(mapOf("code" to code, "message" to message)))

    private fun failed(refused: AmErrors): Map<String, Any?> = failed(refused.code, refused.message ?: "")

    /** How the calls of g's run go to the engine (Run.Caller) : a stream when `each` takes its rows. */
    @Suppress("UNUSED_PARAMETER")
    fun call(run: Run, api: String, args: List<Any?>, each: dev.apimaker.am.Rows?): Map<String, Any?> {
        val body = AmJson.stringify(args)
        val engine = try {
            engine()
        } catch (refused: AmErrors) {
            return failed(refused)
        }
        engine.here?.let { here -> return if (each == null) saidHere(here.sys(api, body)) else streamHere(here, api, body, each) }
        if (each == null) {
            val answer = try {
                send(engine, api, body, HttpResponse.BodyHandlers.ofString())
            } catch (refused: AmErrors) {
                return failed(refused)
            }
            return whole(answer.statusCode(), answer.body(), engine)
        }
        val answer = try {
            send(engine, api, body, HttpResponse.BodyHandlers.ofInputStream())
        } catch (refused: AmErrors) {
            return failed(refused)
        }
        // What the function throws ends the call : the stream is closed, the engine stops sending.
        answer.body().use { stream ->
            val kind = answer.headers().firstValue("content-type").orElse("")
            if (!kind.contains("ndjson")) return whole(answer.statusCode(), stream.readAllBytes().decodeToString(), engine)
            val lines = stream.bufferedReader(Charsets.UTF_8)
            while (true) {
                val line = lines.readLine() ?: return failed(502, "The engine at ${engine.api} stopped before the end of the rows of $api.")
                if (line.isBlank()) continue
                val said = AmJson.parse(line) as? Map<*, *> ?: continue
                if (said.containsKey("done")) {
                    @Suppress("UNCHECKED_CAST")
                    return said["done"] as? Map<String, Any?> ?: failed(502, "The engine said nothing of the end of $api.")
                }
                (said["rows"] as? List<*>)?.forEach { row -> each.take(AmObject.from(row)) }
            }
        }
    }
}

/** For the tests : g with its own surroundings (the variables of the environment and the current folder). */
internal fun gWith(options: ApiMakerGOptions, around: Surroundings) = ApiMakerG(options, around)

/** The folder a test gives as the current one. */
internal fun surroundings(variables: Map<String, String>, folder: File) = Surroundings({ variables[it] }, folder)
