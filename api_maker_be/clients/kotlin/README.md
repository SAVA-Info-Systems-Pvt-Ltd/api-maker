<!-- names:title -->
# dev.apimaker:api-maker-client : Kotlin and Java
<!-- /names:title -->

Keep your Supabase client of Kotlin (supabase-kt), and run your project on the API Maker engine of your app's
`api_maker/` folder, inside the app's process. Java apps use the same engine : `ApiMakerEngine.open(folder)`.

<!-- names:install -->
From Maven Central, in `build.gradle.kts` :

```kotlin
implementation("dev.apimaker:api-maker-client:4.7.0")
```
<!-- /names:install -->

```kotlin
val supabase = createApiMakerClient(System.getenv("SUPABASE_URL"), System.getenv("SUPABASE_ANON_KEY")) {
    install(Postgrest)
    install(Auth)
}
val tasks = supabase.from("tasks").select().decodeList<Task>()
```

```java
File folder = ApiMakerEngine.localFolder(System.getenv("SUPABASE_URL"));   // null : a URL of another machine
ApiMakerEngine engine = ApiMakerEngine.open(folder);
ApiMakerAnswer answer = engine.fetch("GET", "/rest/v1/tasks?select=id,title", List.of(new kotlin.Pair<>("apikey", System.getenv("SUPABASE_ANON_KEY"))), null);
```

- For a local URL, the engine of `./api_maker` runs inside the app's process : supabase-kt is given the engine's
  engine of Ktor (`httpEngine`), so its requests and its web sockets of Realtime reach it by calls of the engine's
  library, never over HTTP. The keys stay yours : the engine takes the same ones.
- `ApiMakerOptions(engine = "auto" | "local" | "remote" | "off", project = "./api_maker", listen = false)` : only when
  the defaults do not fit. `listen` opens the ports of the project too (its API, its admin panel) : one process of a
  machine may.
- `ApiMakerEngine` : `fetch`, `sys`, the sockets of Realtime (`socketAsync`, `send`, `next`, `drop`), and
  `ktorEngine()` for any client of Ktor. The engines stop as the JVM ends.
- `API_MAKER=off` : the URL as it is, plain Supabase, in one variable. For a URL of another machine, supabase-kt asks
  the app for a Ktor HTTP engine, as without API Maker (for example `io.ktor:ktor-client-cio`).
- The library of the engine : `AM_ENGINE_LIBRARY`, else next to `AM_ENGINE_PATH` or to `api_maker_be` on the `PATH`,
  else the engine package of the machine in `node_modules`.

## `g` : the calls of the code of API Maker

`g.sys` of a custom API, in the app : the same calls and answers, what each call takes a class of Java or Kotlin
(`dev.apimaker.am`, written from `types.ts`).

```kotlin
import dev.apimaker.ApiMakerG
import dev.apimaker.am.GetAll

val g = ApiMakerG.create()    // the engine of ./api_maker, in this process : nothing is reached before the first call
val notes = g.sys.db.gen.getAllGen(GetAll("supabase", "postgres", "public.notes").limit(10))
g.sys.db.gen.getAllByStreamGen(GetAll("supabase", "postgres", "public.notes")) { row -> println(row.getString("text")) }
g.sys.cache.setKey("greeting", "hello", 60)
```

```java
ApiMakerG g = ApiMakerG.create();
List<JsonObject> notes = g.sys.db.gen.getAllGen(new GetAll("supabase", "postgres", "public.notes").limit(10));
```

- With a local URL or none, each call is a call of the library of the engine of `./api_maker`, with no key.
  `ApiMakerG.create(ApiMakerGOptions(url = …, key = …))` (or `SUPABASE_URL` and `SUPABASE_SECRET_KEY`) reaches an engine
  of another machine over HTTP, with the project's secret key. A call blocks its thread until it is answered, and
  throws `AmErrors` when it fails. `g` is for a server.
- A table made by a migration has no schema of API Maker : its calls are the ones of `g.sys.db.gen`.

The library runs on Java 17 and later, with supabase-kt 3. The rules are the ones of every adapter of API Maker
(`clients/spec`). Tests : `./gradlew test` (JDK 17 or later) ; on a real engine in the JVM with `AM_TEST_LIBRARY_PROJECT`
and `AM_TEST_G_PROJECT` (an api_maker folder) and `AM_ENGINE_LIBRARY=<libam_engine>`.
