// supabase-kt's client : for a local URL its requests go to the engine of the folder in this process, through the
// library of the engine (its engine of Ktor), never over HTTP. The keys stay yours : the engine takes the same ones.
//
//     val supabase = createApiMakerClient(System.getenv("SUPABASE_URL"), System.getenv("SUPABASE_ANON_KEY")) {
//         install(Postgrest)
//         install(Auth)
//     }
package dev.apimaker

import io.github.jan.supabase.SupabaseClient
import io.github.jan.supabase.SupabaseClientBuilder
import io.github.jan.supabase.createSupabaseClient

fun createApiMakerClient(
    supabaseUrl: String,
    supabaseKey: String,
    apiMaker: ApiMakerOptions = ApiMakerOptions(),
    builder: SupabaseClientBuilder.() -> Unit,
): SupabaseClient = createApiMakerClient(supabaseUrl, supabaseKey, apiMaker, Surroundings.ofTheProcess(), builder)

internal fun createApiMakerClient(
    supabaseUrl: String,
    supabaseKey: String,
    apiMaker: ApiMakerOptions,
    around: Surroundings,
    builder: SupabaseClientBuilder.() -> Unit,
): SupabaseClient {
    val folder = ApiMakerEngine.localFolder(supabaseUrl, apiMaker, around) ?: return createSupabaseClient(supabaseUrl, supabaseKey, builder)
    val engine = Engines.open(folder, ApiMakerEngineOptions(listen = apiMaker.listen), around)
    return createSupabaseClient(supabaseUrl, supabaseKey) {
        builder()
        httpEngine = engine.ktorEngine()
    }
}
