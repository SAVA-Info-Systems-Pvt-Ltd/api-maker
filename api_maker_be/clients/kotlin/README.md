<!-- names:title -->
# dev.apimaker:api-maker-client : Kotlin and Java
<!-- /names:title -->

Keep your Supabase client of Kotlin (supabase-kt), and run your project on the API Maker engine of your app's
`api_maker/` folder. Java apps use the same engine : `ApiMakerEngine.engineUrl(url)` gives the address for any client.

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
String url = ApiMakerEngine.engineUrl(System.getenv("SUPABASE_URL"));
// Give url to your client of PostgREST, Storage or Auth, with your Supabase keys.
```

- For a local URL, the engine of `./api_maker` is attached first (started when it does not run), and its address is
  given to the client. The keys stay yours : the engine takes the same ones.
- `ApiMakerOptions(engine = "auto" | "local" | "remote" | "off", project = "./api_maker")` : only when the defaults do
  not fit.
- `API_MAKER=off` : the URL as it is, plain Supabase, in one variable.
- supabase-kt asks the app for a Ktor HTTP engine, as without API Maker (for example `io.ktor:ktor-client-cio`).
- The engine : `AM_ENGINE_PATH` (an `api_maker_be` program), else `api_maker_be` on the `PATH`, else `npx api-maker`.

The library runs on Java 17 and later, with supabase-kt 3. The rules are the ones of every adapter of API Maker
(`clients/spec`). Tests : `./gradlew test` (JDK 17 or later).
