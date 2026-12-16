// The engine of a project, from Kotlin and Java : found (AM_ENGINE_PATH, else api_maker_be on the PATH, else the npm
// launcher), attached (the running one of the folder, else one started), described by its .run/engine.json. The rules
// are the ones of every adapter (clients/spec).
package dev.apimaker

import java.io.File
import java.net.URI
import kotlin.concurrent.thread
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonPrimitive

/** Where the engine comes from, when the defaults do not fit : `engine` is auto (default), local, remote or off. */
data class ApiMakerOptions @JvmOverloads constructor(val engine: String = "auto", val project: String? = null)

/**
 * What the engine is found with : the variables of the environment and the current folder. An app has the ones of its
 * process ; the JVM cannot change them, so the tests give their own.
 */
internal class Surroundings(val variable: (String) -> String?, val folder: File) {
    companion object {
        fun ofTheProcess() = Surroundings(System::getenv, File(System.getProperty("user.dir")))
    }
}

object ApiMakerEngine {
    private val json = Json { ignoreUnknownKeys = true }

    /** Whether a URL is one of this machine, where an engine next to the app answers. */
    @JvmStatic
    fun isLocal(url: String): Boolean {
        val host = try {
            URI(url).host ?: return false
        } catch (_: Exception) {
            return false
        }
        return host.trim('[', ']') in setOf("127.0.0.1", "localhost", "::1")
    }

    /** The api_maker folder of the app : the one named, else API_MAKER_PROJECT, else ./api_maker. Null without config.toml. */
    @JvmStatic
    @JvmOverloads
    fun projectFolder(named: String?, cwd: File = File(System.getProperty("user.dir"))): File? =
        projectFolder(named, Surroundings(System::getenv, cwd))

    internal fun projectFolder(named: String?, around: Surroundings): File? {
        val name = named?.takeIf { it.isNotEmpty() } ?: around.variable("API_MAKER_PROJECT")?.takeIf { it.isNotEmpty() } ?: "api_maker"
        val given = File(name)
        val folder = (if (given.isAbsolute) given else File(around.folder, name)).canonicalFile
        return folder.takeIf { File(it, "config.toml").isFile }
    }

    /** How the engine's commands are run : AM_ENGINE_PATH, else api_maker_be on the PATH (both take `project verb`), else npx. */
    @JvmStatic
    fun engineCommand(): List<String> = engineCommand(Surroundings.ofTheProcess())

    internal fun engineCommand(around: Surroundings): List<String> {
        around.variable("AM_ENGINE_PATH")?.takeIf { it.isNotEmpty() }?.let { return listOf(it, "project") }
        val windows = System.getProperty("os.name").lowercase().contains("windows")
        val path = around.variable("PATH") ?: ""
        onPath(path, if (windows) "api_maker_be.exe" else "api_maker_be")?.let { return listOf(it, "project") }
        onPath(path, if (windows) "npx.cmd" else "npx")?.let { return listOf(it, "--no-install", "api-maker") }
        throw IllegalStateException(
            "The API Maker engine is not found : set AM_ENGINE_PATH to an api_maker_be program, or install the engine package (npm install ${Names.ENGINE_PACKAGE}).",
        )
    }

    private fun onPath(path: String, name: String): String? =
        path.split(File.pathSeparator).filter { it.isNotEmpty() }.map { File(it, name) }.firstOrNull { it.isFile }?.path

    /** Reads the description an engine printed : lines may come first, the JSON object starts at the first {. */
    @JvmStatic
    fun describe(printed: String): JsonObject {
        val start = printed.indexOf('{')
        check(start >= 0) { "The engine did not describe itself : ${printed.trim()}" }
        val end = printed.lastIndexOf('}')
        return json.parseToJsonElement(printed.substring(start, end + 1)) as JsonObject
    }

    /** The running engine of a folder, else one started : what its .run/engine.json says. */
    @JvmStatic
    fun attach(folder: File): JsonObject = attach(folder, Surroundings.ofTheProcess())

    internal fun attach(folder: File, around: Surroundings): JsonObject {
        val command = engineCommand(around) + listOf("attach", "--json", "--dir=${folder.path}")
        val process = ProcessBuilder(command).start()
        process.outputStream.close()
        // Both streams are read at once : an engine which says much on one of them never waits for the other.
        var said = ""
        val errors = thread(name = "api-maker-attach-errors") { said = process.errorStream.bufferedReader().readText() }
        val printed = process.inputStream.bufferedReader().readText()
        errors.join()
        check(process.waitFor() == 0) { "The engine could not be attached : ${said.trim()}" }
        return describe(printed)
    }

    /** The URL a Supabase client of the app is given : the engine's address when the mode and the URL say so, the URL as it is otherwise. */
    @JvmStatic
    @JvmOverloads
    fun engineUrl(supabaseUrl: String, options: ApiMakerOptions = ApiMakerOptions()): String =
        engineUrl(supabaseUrl, options, Surroundings.ofTheProcess())

    internal fun engineUrl(supabaseUrl: String, options: ApiMakerOptions, around: Surroundings): String {
        val mode = if (around.variable("API_MAKER") == "off") "off" else options.engine
        if (mode == "off" || mode == "remote") return supabaseUrl
        val folder = projectFolder(options.project, around) ?: return supabaseUrl
        if (mode == "auto" && !isLocal(supabaseUrl)) return supabaseUrl
        return attach(folder, around)["api"]?.jsonPrimitive?.contentOrNull ?: supabaseUrl
    }
}
