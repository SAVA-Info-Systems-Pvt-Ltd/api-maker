// supabase-kt's client, the engine of the project attached first. The keys stay yours.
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
): SupabaseClient = createSupabaseClient(ApiMakerEngine.engineUrl(supabaseUrl, apiMaker, around), supabaseKey, builder)
