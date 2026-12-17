package dev.apimaker;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import dev.apimaker.am.AmErrors;
import dev.apimaker.am.GetAll;
import org.junit.jupiter.api.Test;

/** What a Java app writes : the static methods, and the overloads Kotlin makes for Java. */
class JavaUseTest {
    @Test
    void javaCallsTheEngineAsKotlinDoes() {
        assertTrue(ApiMakerEngine.isLocal("http://127.0.0.1:54321"));
        assertFalse(ApiMakerEngine.isLocal("https://abcdefghijklmnop.supabase.co"));
        // A URL of Supabase's cloud in auto mode, and off mode : the URL as it is, no engine in the process.
        assertEquals(null, ApiMakerEngine.localFolder("https://abcdefghijklmnop.supabase.co"));
        assertEquals(null, ApiMakerEngine.localFolder("http://127.0.0.1:54321", new ApiMakerOptions("off")));
        assertEquals("auto", new ApiMakerOptions().getEngine());
        assertFalse(new ApiMakerEngineOptions().getListen());
    }

    @Test
    void javaMakesGAsKotlinDoes() {
        // The overloads Kotlin makes for Java : no engine is reached until the first call, which says what is wrong.
        ApiMakerG g = ApiMakerG.create(new ApiMakerGOptions("http://127.0.0.1:9", "sb_secret_x"));
        AmErrors refused = org.junit.jupiter.api.Assertions.assertThrows(AmErrors.class,
                () -> g.sys.db.gen.getAllGen(new GetAll("supabase", "postgres", "public.notes").limit(10)));
        assertEquals(503, refused.code);
        assertEquals("auto", new ApiMakerGOptions().getEngine());
        g.logger.log("from Java", 1);
        g.close();
    }
}
