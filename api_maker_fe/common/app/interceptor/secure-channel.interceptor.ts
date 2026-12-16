import { HttpErrorResponse, HttpEvent, HttpHandler, HttpHeaders, HttpInterceptor, HttpRequest, HttpResponse } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { from, Observable } from 'rxjs';
import { PanelCallsCS } from '../services/panel-calls-c.s';
import { ISecureResponse, SecureChannelCS } from '../services/secure-channel-c.s';

const encoder = new TextEncoder();
const decoder = new TextDecoder();
/** What Angular takes off the front of a JSON answer (`XSSI_PREFIX`). */
const XSSI_PREFIX = /^\)\]\}',?\n/;

/**
 * Every request of the panel for its backend goes inside the encrypted channel ([`SecureChannelCS`]) : this is the
 * last interceptor, so the headers the others add (the token of the panel) are sealed with the request. Its answer
 * is given back as Angular gives the answer of a request : an `HttpResponse`, or an `HttpErrorResponse` for a status
 * which is no success.
 */
@Injectable()
export class SecureChannelInterceptor implements HttpInterceptor {
    constructor(private channel: SecureChannelCS, private calls?: PanelCallsCS) {
    }

    intercept(req: HttpRequest<any>, next: HttpHandler): Observable<HttpEvent<any>> {
        const url = req.urlWithParams;
        if (!this.channel.isBackendUrl(url)) return next.handle(req);
        return from(this.send(req, url));
    }

    private async send(req: HttpRequest<any>, url: string): Promise<HttpResponse<any>> {
        const headers: Record<string, string> = {};
        for (const name of req.headers.keys()) headers[name.toLowerCase()] = req.headers.getAll(name).join(', ');
        if (!headers.accept) headers.accept = 'application/json, text/plain, */*';
        const body = await bodyOf(req, headers);
        let response: ISecureResponse;
        try {
            response = await this.channel.send({
                method: req.method,
                url,
                headers,
                body,
            });
        } catch (error) {
            // What fetch throws when the backend can not be reached, as Angular answers it.
            throw new HttpErrorResponse({
                error,
                status: 0,
                statusText: 'Unknown Error',
                url,
            });
        }
        const answer = answerOf(req, url, response);
        if (this.calls?.listening && answer.body?.success !== false) this.calls.called.next({ method: req.method, url });
        return answer;
    }
}

/** The body of a request as bytes, as the browser would have sent it, with its type when the request names none. */
async function bodyOf(req: HttpRequest<any>, headers: Record<string, string>): Promise<Uint8Array | null> {
    const body = req.serializeBody();
    if (body === null || body === undefined) return null;
    if (!headers['content-type']) {
        const detected = req.detectContentTypeHeader();
        if (detected) headers['content-type'] = detected;
    }
    if (typeof body === 'string') return encoder.encode(body);
    if (body instanceof ArrayBuffer) return new Uint8Array(body);
    if (body instanceof Blob) {
        if (!headers['content-type'] && body.type) headers['content-type'] = body.type;
        return new Uint8Array(await body.arrayBuffer());
    }
    if (body instanceof FormData) {
        // The parts and their boundary, written by the browser.
        const form = new Response(body);
        headers['content-type'] = form.headers.get('content-type') || 'multipart/form-data';
        return new Uint8Array(await form.arrayBuffer());
    }
    if (body instanceof URLSearchParams) return encoder.encode(body.toString());
    return encoder.encode(String(body));
}

/** The answer as Angular's backend for the browser gives it, for the type of answer the request asked for. */
function answerOf(req: HttpRequest<any>, url: string, response: ISecureResponse): HttpResponse<any> {
    const headers = new HttpHeaders(response.headers);
    const { status, statusText } = response;
    const ok = status >= 200 && status < 300;
    let body: any;
    switch (req.responseType) {
    case 'arraybuffer':
        body = response.body.slice().buffer;
        break;
    case 'blob':
        body = new Blob([response.body], { type: headers.get('content-type') || '' });
        break;
    case 'text':
        body = decoder.decode(response.body);
        break;
    default: {
        const text = decoder.decode(response.body).replace(XSSI_PREFIX, '');
        if (text === '') {
            body = null;
        } else {
            try {
                body = JSON.parse(text);
            } catch (error) {
                if (ok) {
                    throw new HttpErrorResponse({
                        error: {
                            error,
                            text,
                        },
                        headers,
                        status,
                        statusText,
                        url,
                    });
                }
                body = text;
            }
        }
    }
    }
    if (!ok) {
        throw new HttpErrorResponse({
            error: body,
            headers,
            status,
            statusText,
            url,
        });
    }
    return new HttpResponse({
        body,
        headers,
        status,
        statusText,
        url,
    });
}
