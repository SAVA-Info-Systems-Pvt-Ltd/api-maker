// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * What {@code getToken} takes : who asks for a token.
 *
 * <p>{@code new GetToken("api_user", "its_password")}
 */
public final class GetToken extends Params<GetToken> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public GetToken() {
    }

    /** Made with what it is about : {@code u}, {@code p}. A value which is null is left out. */
    public GetToken(String u, String p) {
        u(u);
        p(p);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public GetToken(Map<String, ?> keys) {
        super(keys);
    }

    /** Name of token generator */
    public GetToken name(String name) {
        return put("name", name);
    }

    /** Username. */
    public GetToken u(String u) {
        return put("u", u);
    }

    /** Password. */
    public GetToken p(String p) {
        return put("p", p);
    }

    /** Refresh token for obtaining a new access token without re-authenticating. */
    public GetToken refreshToken(String refreshToken) {
        return put("refresh_token", refreshToken);
    }

    /** Token expiration time in seconds. Used to get only AM user token. */
    public GetToken expiresInSeconds(long expiresInSeconds) {
        return put("expiresInSeconds", expiresInSeconds);
    }
}
