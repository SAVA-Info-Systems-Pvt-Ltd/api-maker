package dev.apimaker;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import org.junit.jupiter.api.Test;

/** What a Java app writes : the static methods, and the overloads Kotlin makes for Java. */
class JavaUseTest {
    @Test
    void javaCallsTheEngineAsKotlinDoes() {
        assertTrue(ApiMakerEngine.isLocal("http://127.0.0.1:54321"));
        assertFalse(ApiMakerEngine.isLocal("https://abcdefghijklmnop.supabase.co"));
        // A URL of Supabase's cloud in auto mode, and off mode : the URL as it is, nothing is started.
        assertEquals("https://abcdefghijklmnop.supabase.co", ApiMakerEngine.engineUrl("https://abcdefghijklmnop.supabase.co"));
        assertEquals("http://127.0.0.1:54321", ApiMakerEngine.engineUrl("http://127.0.0.1:54321", new ApiMakerOptions("off")));
        assertEquals("auto", new ApiMakerOptions().getEngine());
    }
}
