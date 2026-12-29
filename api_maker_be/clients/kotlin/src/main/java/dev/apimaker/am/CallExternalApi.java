// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;
import java.util.Map;

/**
 * What {@code callExternalApi} takes : the request of HTTP to send.
 *
 * <p>{@code new CallExternalApi("https://api.example.com/customers/42")}
 */
public final class CallExternalApi extends Params<CallExternalApi> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public CallExternalApi() {
    }

    /** Made with what it is about : {@code url}. A value which is null is left out. */
    public CallExternalApi(String url) {
        url(url);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public CallExternalApi(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * Target API endpoint URL.
     *
     * <p>Required.
     */
    public CallExternalApi url(String url) {
        return put("url", url);
    }

    /**
     * HTTP method for the request.
     *
     * <p>Default : 'GET'
     */
    public CallExternalApi method(String method) {
        return put("method", method);
    }

    /** Request timeout in milliseconds. */
    public CallExternalApi timeout(long timeout) {
        return put("timeout", timeout);
    }

    /**
     * Request body payload : an object or an array is sent as JSON, a text as it is. {@code bodyType}
     * sends it as a form, as a form of several parts with files, as XML or as bytes.
     */
    public CallExternalApi body(Object body) {
        return put("body", body);
    }

    /** URL query parameters. */
    public CallExternalApi queryParams(Map<String, ?> queryParams) {
        return put("queryParams", queryParams);
    }

    /** HTTP request headers. */
    public CallExternalApi headers(Map<String, ?> headers) {
        return put("headers", headers);
    }

    /** Unique identifier for this API call (useful for referencing in pre/post processing). */
    public CallExternalApi id(String id) {
        return put("id", id);
    }

    /** Data transformations to apply before making the request. */
    public CallExternalApi preProcess(List<DataProcess> preProcess) {
        return put("preProcess", preProcess);
    }

    /** {@code preProcess}, given item after item. */
    public final CallExternalApi preProcess(DataProcess... preProcess) {
        return put("preProcess", listed(preProcess));
    }

    /** Data transformations to apply after receiving the response. */
    public CallExternalApi postProcess(List<DataProcess> postProcess) {
        return put("postProcess", postProcess);
    }

    /** {@code postProcess}, given item after item. */
    public final CallExternalApi postProcess(DataProcess... postProcess) {
        return put("postProcess", listed(postProcess));
    }

    /**
     * Values for the placeholders of the URL : {@code { id: 42 }} fills {@code :id} and {@code {id}} of
     * 'https://api.example.com/customers/:id'. Each value is written as a part of a path ({@code a/b} is
     * {@code a%2Fb}).
     */
    public CallExternalApi pathParams(Map<String, ?> pathParams) {
        return put("pathParams", pathParams);
    }

    /**
     * How a list of {@code queryParams} is written : 'json' is {@code ids=[1,2]}, 'repeat' is {@code
     * ids=1&ids=2}, 'brackets' is {@code ids[]=1&ids[]=2}, 'comma' is {@code ids=1,2}.
     *
     * <p>Default : 'json'
     */
    public CallExternalApi queryArrayFormat(String queryArrayFormat) {
        return put("queryArrayFormat", queryArrayFormat);
    }

    /**
     * The form the body is sent in : 'json', 'form' (application/x-www-form-urlencoded), 'multipart'
     * (multipart/form-data : every key of the body is a field, and {@code { file: 'reports/a.pdf' }} a
     * file of the uploads folder), 'text', 'xml', or 'binary' (bytes, their Base64 text, or {@code { file
     * }}). Without it an object is sent as JSON, or as the form its {@code content-type} header names,
     * and a text as it is.
     */
    public CallExternalApi bodyType(String bodyType) {
        return put("bodyType", bodyType);
    }

    /**
     * Who asks : {@code { type: 'basic', username, password }}, {@code { type: 'bearer', token }}, {@code
     * { type: 'apiKey', name, value, in: 'header' | 'query' }}, or {@code { type: 'oauth2', tokenUrl,
     * clientId, clientSecret, scope }}, whose token is asked for, kept until it ends and renewed when the
     * API refuses it.
     */
    public CallExternalApi auth(Map<String, ?> auth) {
        return put("auth", auth);
    }

    /**
     * How the body of the answer is given : 'auto' (JSON when it is JSON, else its text, and its bytes
     * when it is no text), 'json' (anything else is an error), 'text', 'base64' (its bytes as Base64
     * text) or 'buffer' (its bytes).
     *
     * <p>Default : 'auto'
     */
    public CallExternalApi responseType(String responseType) {
        return put("responseType", responseType);
    }

    /**
     * Saves the body of the answer as a file of the uploads folder, and answers with {@code file} :
     * {@code true} for a place of its own, the place of the file ('reports/a.pdf'), a folder
     * ('reports/'), or {@code { path, fileName }}. Redirects are followed. An answer whose status is not
     * 200 to 299 is no file : it is given as any other answer.
     */
    public CallExternalApi download(Object download) {
        return put("download", download);
    }

    /**
     * Follows the redirects of the answer : {@code true} for 10 at most, or how many. Another server is
     * not sent the {@code authorization} and {@code cookie} headers.
     *
     * <p>Default : false
     */
    public CallExternalApi followRedirects(Object followRedirects) {
        return put("followRedirects", followRedirects);
    }

    /**
     * Sends the request again when it failed : how many times, or {@code { count, delay, factor,
     * maxDelay, statusCodes, onNetworkError }}. The statuses 408, 429, 500, 502, 503 and 504 are tried
     * again, and a request which got no answer ; a {@code Retry-After} header of the answer is waited
     * for.
     */
    public CallExternalApi retry(Object retry) {
        return put("retry", retry);
    }

    /**
     * Throws when the status of the answer is 400 or above : the error has the status as its {@code
     * code}, and the {@code statusCode}, the {@code headers} and the {@code body} of the answer.
     *
     * <p>Default : false
     */
    public CallExternalApi throwOnError(boolean throwOnError) {
        return put("throwOnError", throwOnError);
    }

    /**
     * The call may fail : a failure is not thrown, the answer has {@code ok: false} and the {@code
     * error}, and the calls after it run.
     *
     * <p>Default : false
     */
    public CallExternalApi allowFailure(boolean allowFailure) {
        return put("allowFailure", allowFailure);
    }

    /** The most bytes of the answer : 64 MB when it is not given, 2 GB for a {@code download}. */
    public CallExternalApi maxResponseSize(long maxResponseSize) {
        return put("maxResponseSize", maxResponseSize);
    }

    /**
     * The address has to be on the internet : for one somebody typed (a webhook, a domain). The server
     * looks it up once and refuses it when it leads to the machine itself, to a private network or to the
     * metadata of a cloud, and so does each redirect which is followed. The error says no more than that.
     *
     * <p>Default : false
     */
    public CallExternalApi onlyPublicAddresses(boolean onlyPublicAddresses) {
        return put("onlyPublicAddresses", onlyPublicAddresses);
    }
}
