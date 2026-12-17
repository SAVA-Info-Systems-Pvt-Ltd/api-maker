/*
 * API Maker as a library of an app (crate am-library, file libam_engine.so / libam_engine.dylib / am_engine.dll) : the
 * engine of the app's project folder (api_maker/) inside the app's own process, reached by these functions instead of
 * the network. The clients of API Maker load it : supabase-js and the other clients of Supabase send their requests
 * here, g.sys makes its calls here, Realtime's sockets open here.
 *
 * Texts and bytes are given by their first byte and their length : nothing ends with a zero byte, but the name of the
 * build. What the library gives (AmBytes) is its own : it is given back with am_engine_free, once. Every function may
 * be called from any thread ; none waits but the ones whose name ends with _wait, am_engine_wait, am_engine_describe,
 * am_engine_take and am_engine_close, and none of those is called from a function AmDone.
 *
 * How a request and an answer are written (little-endian lengths) :
 *
 *   head of a request : u32 length, method ; u32 length, target (path and query) ; u32 count of headers, then for
 *                       each : u32 length, name ; u32 length, value. The body is given apart.
 *   answer            : u16 status ; u16 flags (AM_STREAMED) ; u32 count of headers, then for each : u32 length,
 *                       name ; u32 length, value ; u64 stream (only when AM_STREAMED) ; the body (the rest).
 *   piece             : u8 kind (AM_END, AM_DATA, AM_BINARY, AM_FAILED), then its bytes.
 *
 * An answer is given on the thread which asks (_wait), to a function of the app (done, called on a thread of the
 * engine : it copies the answer and comes back at once), or into a queue of the app (queue, when done is NULL).
 */
#ifndef AM_ENGINE_H
#define AM_ENGINE_H

#include <stddef.h>
#include <stdint.h>

/* The version of these functions (am_engine_abi). */
#define AM_ENGINE_ABI 1

/* The body of an answer comes in pieces, from the stream it names. */
#define AM_STREAMED 1

/* The kinds of the pieces of a stream. */
#define AM_END 0    /* no more pieces : the stream ended, the socket closed */
#define AM_DATA 1   /* bytes of a body, a line of a call of g.sys, a message of text of a socket */
#define AM_BINARY 2 /* a message of bytes of a socket */
#define AM_FAILED 3 /* the stream failed : the bytes say why ; nothing comes after it */

/* The values of a call of g.sys in the form of the runner of JavaScript (dates, bytes, ids keep their kinds). */
#define AM_TAGGED 1

/* Bytes the library made : `len` bytes at `ptr`. Given back with am_engine_free, once. */
typedef struct {
    uint8_t *ptr;
    size_t len;
    size_t cap;
} AmBytes;

/* A function of the app which is handed an answer, on a thread of the engine : `context` as the app gave it, the
 * number of what it answers, the answer (the library's : gone when the function comes back). */
typedef void (*AmDone)(void *context, uint64_t id, const uint8_t *answer, size_t len);

/* The version of these functions : AM_ENGINE_ABI. */
uint32_t am_engine_abi(void);

/* The name of the sources the library was built from : sixteen hexadecimal digits, ended by a zero byte. */
const char *am_engine_build(void);

/* Gives bytes of the library back. */
void am_engine_free(AmBytes bytes);

/*
 * Opens the engine of a project folder in this process. `options` : JSON,
 *   {"project": "/app/api_maker", "listen": false, "log": "file" | "stderr" | "off", "env": {"am__…": "…"}}
 * `listen` : the ports of the project open too (its APIs, the admin panel) ; one process of a machine may. Its number,
 * or 0 with why in `error`. The engine starts beside the app : requests wait until it answers. An engine opened twice
 * is the same one : each open is closed once.
 */
uint64_t am_engine_open(const uint8_t *options, size_t len, AmBytes *error);

/* Waits at most `millis` ms until the engine answers : 1 once it does, 0 while it starts, -1 when it could not
 * start (why in `error`). */
int32_t am_engine_wait(uint64_t engine, uint32_t millis, AmBytes *error);

/* Closes an open : the last one stops the engine, waiting at most `millis` ms while it finishes. */
void am_engine_close(uint64_t engine, uint32_t millis);

/* What the engine says of itself (JSON : its project, its keys, `api`). 1, or 0 with why in `answer`. */
int32_t am_engine_describe(uint64_t engine, AmBytes *answer);

/* A request of the app : answered as the port of the engine answers it. 1 when it was sent, 0 when neither `done`
 * nor `queue` was given. */
int32_t am_engine_fetch(uint64_t engine, const uint8_t *head, size_t head_len, const uint8_t *body, size_t body_len,
                        uint64_t queue, AmDone done, void *context, uint64_t id);
void am_engine_fetch_wait(uint64_t engine, const uint8_t *head, size_t head_len, const uint8_t *body,
                          size_t body_len, AmBytes *answer);

/* A call of g.sys, as the code of the project makes it : `call` names it ("db.getAll"), `args` is the list of its
 * arguments (JSON ; empty : none), `flags` AM_TAGGED or 0. The answer's body is what a runner is answered
 * ({"ok":true,"value":…}) ; a call which hands its rows over is a stream of lines ({"rows":[…]}, then {"done":…}). */
int32_t am_engine_sys(uint64_t engine, const uint8_t *call, size_t call_len, const uint8_t *args, size_t args_len,
                      uint32_t flags, uint64_t queue, AmDone done, void *context, uint64_t id);
void am_engine_sys_wait(uint64_t engine, const uint8_t *call, size_t call_len, const uint8_t *args, size_t args_len,
                        uint32_t flags, AmBytes *answer);

/* Opens a socket of Realtime's channels (head : GET /realtime/v1/websocket?apikey=…&vsn=…) : 101 and the stream of
 * what it is sent, or why it was refused. */
int32_t am_engine_socket(uint64_t engine, const uint8_t *head, size_t head_len, uint64_t queue, AmDone done,
                         void *context, uint64_t id);
void am_engine_socket_wait(uint64_t engine, const uint8_t *head, size_t head_len, AmBytes *answer);

/* Says a message on a socket : text (UTF-8), or bytes when `binary` is not 0. 1, or 0 when it is closed. */
int32_t am_engine_send(uint64_t socket, uint32_t binary, const uint8_t *data, size_t len);

/* The next piece of a stream or of a socket, made when it is asked for (AM_END once there is none). */
int32_t am_engine_next(uint64_t stream, uint64_t queue, AmDone done, void *context, uint64_t id);
void am_engine_next_wait(uint64_t stream, AmBytes *piece);

/* Lets a stream go before its end, or closes a socket. */
void am_engine_drop(uint64_t stream);

/* A new queue of answers : its number. */
uint64_t am_engine_queue(void);

/* The next answer of a queue, waited for at most `millis` ms : 1 with it, 0 when none came, -1 when there is no such
 * queue. */
int32_t am_engine_take(uint64_t queue, uint32_t millis, uint64_t *id, AmBytes *answer);

/* The next answer of a queue when one waits : 1 with it, 0 when none waits, -1 when there is no such queue. */
int32_t am_engine_poll(uint64_t queue, uint64_t *id, AmBytes *answer);

/* The descriptor which is readable while answers wait (Unix) : an event loop watches it and polls the queue until it
 * is empty. Nothing is read from it. -1 where there is none. */
int32_t am_engine_signal(uint64_t queue);

/* Closes a queue : what waits is let go, the threads which wait go. */
void am_engine_queue_close(uint64_t queue);

#endif
