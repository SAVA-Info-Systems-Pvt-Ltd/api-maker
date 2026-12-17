// What a call of g.sys answers, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/** Response structure for token generation API calls. */
public final class TokenResponse extends JsonObject {
    private static final long serialVersionUID = 1L;

    /** Made of the keys of an object of JSON, as they are. */
    public TokenResponse(Map<String, ?> keys) {
        super(keys);
    }

    /** What the backend answered, as this : without keys when it answered no object. */
    static TokenResponse of(Object answered) {
        return new TokenResponse(Read.object(answered));
    }

    /** JWT authentication token. */
    public String getToken() {
        return getString("token");
    }

    /** Refresh token for obtaining new access tokens. */
    public String getRefreshToken() {
        return getString("refresh_token");
    }

    /** Token expiration time. */
    public long getExpiresIn() {
        return getLong("expires_in");
    }
}
