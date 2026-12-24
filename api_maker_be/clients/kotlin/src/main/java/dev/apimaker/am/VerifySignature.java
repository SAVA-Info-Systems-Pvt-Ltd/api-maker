// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * What {@code verifySignature} takes : the secret, what the caller signed, and the signature it sent.
 *
 * <p>{@code new VerifySignature("…", "…")}
 */
public final class VerifySignature extends Params<VerifySignature> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public VerifySignature() {
    }

    /** Made with what it is about : {@code secret}, {@code signature}. A value which is null is left out. */
    public VerifySignature(String secret, String signature) {
        secret(secret);
        signature(signature);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public VerifySignature(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * The secret you share with the caller. An empty one is an error : it would let everybody in.
     *
     * <p>Required.
     */
    public VerifySignature secret(String secret) {
        return put("secret", secret);
    }

    /**
     * What the caller signed : the body as it came, often with a time before it. Without it, {@code
     * signature} is a shared key : compared with the secret itself.
     */
    public VerifySignature payload(String payload) {
        return put("payload", payload);
    }

    /** 'utf8' (the default), or 'base64' for a payload like {@code g.req.rawBody}. */
    public VerifySignature payloadEncoding(String payloadEncoding) {
        return put("payloadEncoding", payloadEncoding);
    }

    /**
     * The signature as the caller sent it, in hex or in Base64. What stands before it ({@code sha256=})
     * is left out.
     *
     * <p>Required.
     */
    public VerifySignature signature(String signature) {
        return put("signature", signature);
    }

    /** The hash of the HMAC : 'sha256' by default. */
    public VerifySignature algorithm(String algorithm) {
        return put("algorithm", algorithm);
    }

    /**
     * When the caller signed it (seconds or milliseconds since 1970, or a date), for a signature which
     * counts for a while only. Sign it with the payload, else anybody can change it.
     */
    public VerifySignature timestamp(Object timestamp) {
        return put("timestamp", timestamp);
    }

    /** With {@code timestamp} : how old a signature may be. 300 by default. */
    public VerifySignature toleranceSeconds(long toleranceSeconds) {
        return put("toleranceSeconds", toleranceSeconds);
    }
}
