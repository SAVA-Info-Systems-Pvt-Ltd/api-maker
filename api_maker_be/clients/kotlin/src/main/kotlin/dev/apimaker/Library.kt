// The engine of the app's project folder, inside this process : the library of the engine (libam_engine), loaded by the
// JVM (System.load) and called through its functions of JNI (EngineNative), without the network. Every request of
// supabase-kt (its engine of Ktor : ApiMakerEngine.ktorEngine), every socket of Realtime and every call of g of the
// local engine goes through here : no HTTP between the app and its engine.
//
//     val engine = ApiMakerEngine.open(File("api_maker"))
//     val answer = engine.fetch("GET", "/rest/v1/notes?select=*", listOf("apikey" to key))
//
// A call which waits (`fetch`, `sys`, `next`) waits on the thread which makes it while the engine works on its own
// threads. A call which is answered later (`fetchAsync`, …) gets its answer through a queue of the library which one
// thread of the client takes from : no thread of the engine ever enters the JVM.
package dev.apimaker

import io.ktor.client.engine.HttpClientEngineBase
import io.ktor.client.engine.HttpClientEngineCapability
import io.ktor.client.engine.HttpClientEngineConfig
import io.ktor.client.engine.callContext
import io.ktor.client.plugins.HttpTimeoutCapability
import io.ktor.client.plugins.websocket.WebSocketCapability
import io.ktor.client.request.HttpRequestData
import io.ktor.client.request.HttpResponseData
import io.ktor.client.request.isUpgradeRequest
import io.ktor.http.Headers
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpProtocolVersion
import io.ktor.http.HttpStatusCode
import io.ktor.http.content.OutgoingContent
import io.ktor.util.date.GMTDate
import io.ktor.utils.io.ByteChannel
import io.ktor.utils.io.ByteReadChannel
import io.ktor.utils.io.InternalAPI
import io.ktor.utils.io.close
import io.ktor.utils.io.toByteArray
import io.ktor.utils.io.writeFully
import io.ktor.websocket.CloseReason
import io.ktor.websocket.Frame
import io.ktor.websocket.WebSocketExtension
import io.ktor.websocket.WebSocketSession
import io.ktor.websocket.readBytes
import io.ktor.websocket.readText
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.time.Duration
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicLong
import kotlin.concurrent.thread
import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.ReceiveChannel
import kotlinx.coroutines.channels.SendChannel
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive

/** How the engine of a folder runs in this process : `listen` opens the ports of the project too (one process of a machine may) ; `log` is file (api_maker/.run/app.log), stderr or off. */
data class ApiMakerEngineOptions @JvmOverloads constructor(val listen: Boolean = false, val log: String = "file")

/** An answer of the engine : its status, its headers, the stream its body comes from when it comes in pieces, its body. */
class ApiMakerAnswer(val status: Int, val headers: List<Pair<String, String>>, val stream: Long?, val body: ByteArray) {
    /** The value of a header : the first of that name, case aside. */
    fun header(name: String): String? = headers.firstOrNull { it.first.equals(name, ignoreCase = true) }?.second

    /** The body as a text. */
    fun text(): String = body.decodeToString()
}

/** A piece of a stream or of a socket : its kind and its bytes. */
class ApiMakerPiece(val kind: Int, val data: ByteArray) {
    companion object {
        /** No more pieces : the stream ended, the socket closed. */
        const val END = 0

        /** Bytes of a body, a line of a call of g, a message of text of a socket. */
        const val DATA = 1

        /** A message of bytes of a socket. */
        const val BINARY = 2

        /** The stream failed : its bytes say why. */
        const val FAILED = 3
    }
}

/** What the engine of this process does : the instance methods of ApiMakerEngine. */
interface EngineInProcess {
    /** Waits at most `patience` until the engine answers : true once it does, false while it still starts ; throws why it could not start. */
    fun waitFor(patience: Duration): Boolean

    /** What the engine says of itself : its project, its keys, `api` (where it answers). It waits until the engine answers. */
    fun describe(): JsonObject

    /** A request : its answer, as the port of the engine answers it. */
    fun fetch(method: String, target: String, headers: List<Pair<String, String>>, body: ByteArray?): ApiMakerAnswer

    /** `fetch`, its answer given later. */
    fun fetchAsync(method: String, target: String, headers: List<Pair<String, String>>, body: ByteArray?): CompletableFuture<ApiMakerAnswer>

    /** A call of g.sys : `args` the list of its arguments as JSON. A call which hands its rows over has a stream. */
    fun sys(call: String, args: String): ApiMakerAnswer

    /** Opens a socket of Realtime (/realtime/v1/websocket?apikey=…&vsn=…) : 101 and its stream, or why it was refused. */
    fun socketAsync(target: String, headers: List<Pair<String, String>>): CompletableFuture<ApiMakerAnswer>

    /** Says a message on a socket : false once it is closed. */
    fun send(socket: Long, data: ByteArray, binary: Boolean): Boolean

    /** The next piece of a stream or of a socket. */
    fun next(stream: Long): ApiMakerPiece

    /** `next`, given later. */
    fun nextAsync(stream: Long): CompletableFuture<ApiMakerPiece>

    /** Lets a stream go before its end, or closes a socket : a piece which is awaited comes at once, as END. */
    fun drop(stream: Long)
}

/** The functions of JNI of the library of the engine (crates/am-engine/src/jvm.rs). */
internal object EngineNative {
    @JvmStatic external fun abi(): Int

    @JvmStatic external fun open(options: ByteArray): Long

    @JvmStatic external fun waitFor(engine: Long, millis: Int): Int

    @JvmStatic external fun close(engine: Long, millis: Int)

    @JvmStatic external fun describe(engine: Long): ByteArray

    @JvmStatic external fun fetchWait(engine: Long, head: ByteArray, body: ByteArray?): ByteArray

    @JvmStatic external fun fetch(engine: Long, head: ByteArray, body: ByteArray?, queue: Long, id: Long): Int

    @JvmStatic external fun sysWait(engine: Long, call: ByteArray, args: ByteArray, flags: Int): ByteArray

    @JvmStatic external fun socket(engine: Long, head: ByteArray, queue: Long, id: Long): Int

    @JvmStatic external fun send(socket: Long, binary: Boolean, data: ByteArray): Boolean

    @JvmStatic external fun next(stream: Long, queue: Long, id: Long): Int

    @JvmStatic external fun nextWait(stream: Long): ByteArray

    @JvmStatic external fun drop(stream: Long)

    @JvmStatic external fun queue(): Long

    @JvmStatic external fun take(queue: Long, millis: Int): ByteArray?
}

/** The version of the functions of the library this client calls (`am_engine_abi`). */
internal const val LIBRARY_ABI = 1

/** The answers which come later : a queue of the library, which one daemon thread takes from, each completing its future. */
internal object Answers {
    private val waiting = ConcurrentHashMap<Long, CompletableFuture<ByteArray>>()
    private val numbers = AtomicLong()
    private val queue: Long by lazy {
        EngineNative.queue().also { queue ->
            thread(isDaemon = true, name = "am-engine-answers") {
                while (true) {
                    val taken = EngineNative.take(queue, 1000) ?: continue
                    if (taken.isEmpty()) return@thread
                    val id = ByteBuffer.wrap(taken, 0, 8).order(ByteOrder.LITTLE_ENDIAN).long
                    waiting.remove(id)?.complete(taken.copyOfRange(8, taken.size))
                }
            }
        }
    }

    /** Sends something whose answer comes into the queue : the future of its answer. */
    fun ask(send: (queue: Long, id: Long) -> Int): CompletableFuture<ByteArray> {
        val id = numbers.incrementAndGet()
        val answered = CompletableFuture<ByteArray>()
        waiting[id] = answered
        if (send(queue, id) != 1) {
            waiting.remove(id)
            answered.completeExceptionally(IllegalStateException("The API Maker engine of this process could not be asked."))
        }
        return answered
    }
}

/** The head of a request, as the library reads it : the method, the target, the headers, lengths little-endian. */
internal fun writeHead(method: String, target: String, headers: List<Pair<String, String>>): ByteArray {
    val texts = buildList {
        add(method.encodeToByteArray())
        add(target.encodeToByteArray())
        headers.forEach { (name, value) ->
            add(name.encodeToByteArray())
            add(value.encodeToByteArray())
        }
    }
    val buffer = ByteBuffer.allocate(4 + texts.sumOf { 4 + it.size }).order(ByteOrder.LITTLE_ENDIAN)
    texts.forEachIndexed { index, text ->
        if (index == 2) buffer.putInt(headers.size)
        buffer.putInt(text.size)
        buffer.put(text)
    }
    if (headers.isEmpty()) buffer.putInt(0)
    return buffer.array()
}

/** An answer, as the library writes it. */
internal fun readAnswer(data: ByteArray): ApiMakerAnswer {
    val buffer = ByteBuffer.wrap(data).order(ByteOrder.LITTLE_ENDIAN)
    val status = buffer.short.toInt() and 0xffff
    val flags = buffer.short.toInt() and 0xffff
    val count = buffer.int
    fun text(): String {
        val bytes = ByteArray(buffer.int)
        buffer.get(bytes)
        return bytes.decodeToString()
    }
    val headers = List(count) { text() to text() }
    val stream = if (flags and 1 != 0) buffer.long else null
    return ApiMakerAnswer(status, headers, stream, data.copyOfRange(buffer.position(), data.size))
}

private fun pieceOf(data: ByteArray): ApiMakerPiece =
    if (data.isEmpty()) ApiMakerPiece(ApiMakerPiece.END, data) else ApiMakerPiece(data[0].toInt(), data.copyOfRange(1, data.size))

/** The instance methods of an engine of this process, by its number. */
internal class InProcess(private val id: Long) : EngineInProcess {
    override fun waitFor(patience: Duration): Boolean = EngineNative.waitFor(id, patience.toMillis().coerceIn(0, Int.MAX_VALUE.toLong()).toInt()) == 1

    override fun describe(): JsonObject = Json.parseToJsonElement(EngineNative.describe(id).decodeToString()) as JsonObject

    override fun fetch(method: String, target: String, headers: List<Pair<String, String>>, body: ByteArray?): ApiMakerAnswer =
        readAnswer(EngineNative.fetchWait(id, writeHead(method, target, headers), body))

    override fun fetchAsync(method: String, target: String, headers: List<Pair<String, String>>, body: ByteArray?): CompletableFuture<ApiMakerAnswer> {
        val head = writeHead(method, target, headers)
        return Answers.ask { queue, number -> EngineNative.fetch(id, head, body, queue, number) }.thenApply(::readAnswer)
    }

    override fun sys(call: String, args: String): ApiMakerAnswer = readAnswer(EngineNative.sysWait(id, call.encodeToByteArray(), args.encodeToByteArray(), 0))

    override fun socketAsync(target: String, headers: List<Pair<String, String>>): CompletableFuture<ApiMakerAnswer> {
        val head = writeHead("GET", target, headers)
        return Answers.ask { queue, number -> EngineNative.socket(id, head, queue, number) }.thenApply(::readAnswer)
    }

    override fun send(socket: Long, data: ByteArray, binary: Boolean): Boolean = EngineNative.send(socket, binary, data)

    override fun next(stream: Long): ApiMakerPiece = pieceOf(EngineNative.nextWait(stream))

    override fun nextAsync(stream: Long): CompletableFuture<ApiMakerPiece> = Answers.ask { queue, number -> EngineNative.next(stream, queue, number) }.thenApply(::pieceOf)

    override fun drop(stream: Long) = EngineNative.drop(stream)
}

/** The engines of this process, by their folder, and the library they run from. */
internal object Engines {
    private val open = HashMap<File, ApiMakerEngine>()
    private var loaded: File? = null

    val libraryLoaded: Boolean @Synchronized get() = loaded != null

    /** The file of the library of the engine on this system. */
    val libraryFile: String
        get() {
            val system = System.getProperty("os.name").lowercase()
            return when {
                system.contains("windows") -> "am_engine.dll"
                system.contains("mac") -> "libam_engine.dylib"
                else -> "libam_engine.so"
            }
        }

    private fun npmPlatform(): String {
        val name = System.getProperty("os.name").lowercase()
        val system = when {
            name.contains("windows") -> "win32"
            name.contains("mac") -> "darwin"
            else -> "linux"
        }
        val arch = when (val machine = System.getProperty("os.arch").lowercase()) {
            "amd64", "x86_64" -> "x64"
            "aarch64", "arm64" -> "arm64"
            else -> machine
        }
        return "$system-$arch"
    }

    fun libraryPath(around: Surroundings): File {
        around.variable("AM_ENGINE_LIBRARY")?.takeIf { it.isNotEmpty() }?.let { named ->
            val file = File(named).absoluteFile
            check(file.isFile) { "AM_ENGINE_LIBRARY names ${file.path}, which is not there : the file of the API Maker engine library ($libraryFile)." }
            return file
        }
        val places = mutableListOf<File>()
        around.variable("AM_ENGINE_PATH")?.takeIf { it.isNotEmpty() }?.let { places += File(File(it).absoluteFile.parentFile, libraryFile) }
        val windows = System.getProperty("os.name").lowercase().contains("windows")
        (around.variable("PATH") ?: "").split(File.pathSeparator).filter { it.isNotEmpty() }
            .firstOrNull { File(it, if (windows) "api_maker_be.exe" else "api_maker_be").isFile }
            ?.let { places += File(it, libraryFile) }
        val packaged = "${Names.ENGINE_PACKAGE}-${npmPlatform()}".split('/').joinToString(File.separator)
        var folder: File? = around.folder.absoluteFile
        while (folder != null) {
            places += File(File(File(folder, "node_modules"), packaged), libraryFile)
            folder = folder.parentFile
        }
        return places.firstOrNull { it.isFile } ?: throw IllegalStateException(
            "The API Maker engine library ($libraryFile) is not found : npm install ${Names.ENGINE_PACKAGE} in the app's folder (or set AM_ENGINE_LIBRARY to the file of the library).",
        )
    }

    @Synchronized
    private fun load(around: Surroundings) {
        if (loaded != null) return
        val library = libraryPath(around)
        try {
            System.load(library.path)
        } catch (error: UnsatisfiedLinkError) {
            throw IllegalStateException("The API Maker engine library at ${library.path} could not be loaded : ${error.message}")
        }
        val abi = EngineNative.abi()
        check(abi == LIBRARY_ABI) { "The API Maker engine library at ${library.path} speaks version $abi of its functions, this client $LIBRARY_ABI : update both." }
        loaded = library
        // The engines finish what their requests left behind as the JVM ends (SIGTERM, Ctrl+C included) : the locks of
        // their schedulers and of Realtime go at once, their sandboxes are removed.
        Runtime.getRuntime().addShutdownHook(Thread({ closeAll(Duration.ofSeconds(5)) }, "am-engine-close"))
    }

    @Synchronized
    fun open(folder: File, options: ApiMakerEngineOptions, around: Surroundings): ApiMakerEngine {
        val canonical = folder.canonicalFile
        open[canonical]?.let { known ->
            check(known.listen == options.listen) { "The API Maker engine of $canonical runs in this process with listen ${known.listen} : open it the same way." }
            return known
        }
        load(around)
        val said = JsonObject(mapOf("project" to JsonPrimitive(canonical.path), "listen" to JsonPrimitive(options.listen), "log" to JsonPrimitive(options.log)))
        val id = EngineNative.open(said.toString().encodeToByteArray())
        return ApiMakerEngine(id, canonical, options.listen).also { open[canonical] = it }
    }

    fun close(engine: ApiMakerEngine, patience: Duration) {
        synchronized(this) {
            if (open[engine.folder] === engine) open.remove(engine.folder)
        }
        EngineNative.close(engine.id, patience.toMillis().coerceIn(0, Int.MAX_VALUE.toLong()).toInt())
    }

    fun closeAll(patience: Duration) {
        val all = synchronized(this) { open.values.toList() }
        all.forEach { close(it, patience) }
    }
}

/** The headers of a network, which the engine of this process has not : it compresses nothing for it. */
private val LEFT_OUT = setOf("accept-encoding", "connection", "keep-alive", "transfer-encoding", "upgrade", "host", "content-length")

/** The engine of Ktor which sends every request to the engine of this process : the address of the URL is not looked at, its path and query are the engine's. */
@OptIn(InternalAPI::class)
internal class ApiMakerKtorEngine(private val engine: ApiMakerEngine) : HttpClientEngineBase("api-maker") {
    override val config = HttpClientEngineConfig()

    override val supportedCapabilities: Set<HttpClientEngineCapability<*>> = setOf(HttpTimeoutCapability, WebSocketCapability)

    override suspend fun execute(data: HttpRequestData): HttpResponseData {
        val context = callContext()
        val began = GMTDate()
        val headers = buildList {
            data.headers.forEach { name, values -> if (name.lowercase() !in LEFT_OUT) values.forEach { add(name to it) } }
            data.body.contentType?.let { if (data.headers[HttpHeaders.ContentType] == null) add(HttpHeaders.ContentType to it.toString()) }
            data.body.headers.forEach { name, values -> if (name.lowercase() !in LEFT_OUT) values.forEach { add(name to it) } }
        }
        val target = data.url.encodedPathAndQuery
        if (data.isUpgradeRequest()) {
            val answer = engine.socketAsync(target, headers).await()
            check(answer.status == 101 && answer.stream != null) { "The engine refused the socket of Realtime (${answer.status}) : ${answer.text()}" }
            val session = EngineWebSocketSession(engine, answer.stream, context)
            return HttpResponseData(HttpStatusCode.SwitchingProtocols, began, Headers.Empty, HttpProtocolVersion.HTTP_1_1, session, context)
        }
        val body = bytesOf(data.body)
        val timeout = data.getCapabilityOrNull(HttpTimeoutCapability)?.requestTimeoutMillis
        val answering = engine.fetchAsync(data.method.value, target, headers, body)
        val answer = if (timeout != null && timeout < Long.MAX_VALUE) withTimeout(timeout) { answering.await() } else answering.await()
        val answered = Headers.build { answer.headers.forEach { (name, value) -> if (name.lowercase() != "content-length") append(name, value) } }
        val channel: Any = answer.stream?.let { stream -> pieces(stream, context) } ?: ByteReadChannel(answer.body)
        return HttpResponseData(HttpStatusCode.fromValue(answer.status), began, answered, HttpProtocolVersion.HTTP_1_1, channel, context)
    }

    /** The bytes of the body of a request of Ktor. */
    private suspend fun bytesOf(content: OutgoingContent): ByteArray? = when (content) {
        is OutgoingContent.ByteArrayContent -> content.bytes()
        is OutgoingContent.ReadChannelContent -> content.readFrom().toByteArray()
        is OutgoingContent.WriteChannelContent -> {
            val channel = ByteChannel()
            CoroutineScope(callContext()).launch {
                content.writeTo(channel)
                channel.close()
            }
            channel.toByteArray()
        }
        is OutgoingContent.ContentWrapper -> bytesOf(content.delegate())
        else -> null
    }

    /** A body which comes in pieces, read from the engine as Ktor reads it. */
    private fun pieces(stream: Long, context: CoroutineContext): ByteReadChannel {
        val channel = ByteChannel()
        CoroutineScope(context).launch {
            try {
                while (true) {
                    val piece = engine.nextAsync(stream).await()
                    when (piece.kind) {
                        ApiMakerPiece.DATA, ApiMakerPiece.BINARY -> channel.writeFully(piece.data)
                        ApiMakerPiece.END -> break
                        else -> throw java.io.IOException(piece.data.decodeToString())
                    }
                }
                channel.close()
            } catch (error: Throwable) {
                engine.drop(stream)
                channel.close(error)
            }
        }
        return channel
    }
}

/** A socket of Realtime of the engine of this process, as Ktor's plugin of web sockets takes a session of an engine. */
private class EngineWebSocketSession(
    private val engine: ApiMakerEngine,
    private val socket: Long,
    context: CoroutineContext,
) : WebSocketSession {
    override val coroutineContext: CoroutineContext = context + Job(context[Job])
    private val received = Channel<Frame>(Channel.UNLIMITED)
    private val said = Channel<Frame>(Channel.UNLIMITED)

    override val incoming: ReceiveChannel<Frame> get() = received
    override val outgoing: SendChannel<Frame> get() = said
    override val extensions: List<WebSocketExtension<*>> get() = emptyList()
    override var masking: Boolean = false
    override var maxFrameSize: Long = Long.MAX_VALUE

    init {
        launch {
            while (true) {
                val piece = engine.nextAsync(socket).await()
                when (piece.kind) {
                    ApiMakerPiece.DATA -> received.send(Frame.Text(piece.data.decodeToString()))
                    ApiMakerPiece.BINARY -> received.send(Frame.Binary(true, piece.data))
                    else -> {
                        received.send(Frame.Close(CloseReason(CloseReason.Codes.NORMAL, "")))
                        received.close()
                        return@launch
                    }
                }
            }
        }
        launch {
            for (frame in said) {
                when (frame) {
                    is Frame.Text -> engine.send(socket, frame.readText().encodeToByteArray(), false)
                    is Frame.Binary -> engine.send(socket, frame.readBytes(), true)
                    is Frame.Close -> {
                        engine.drop(socket)
                        break
                    }
                    else -> {}
                }
            }
        }
    }

    override suspend fun flush() {}

    @Deprecated("Use cancel() instead.", ReplaceWith("cancel()"))
    override fun terminate() {
        engine.drop(socket)
        said.close()
    }
}
