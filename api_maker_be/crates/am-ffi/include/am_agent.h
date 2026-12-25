/*
 * The agent of a sandbox of API Maker, as a library of functions of C (crate am-ffi : libam_agent.so).
 *
 * The addon of Node.js, Bun and Deno (crate am-napi) loads it, and hands it the pipe to its backend when the runner
 * starts. See crates/am-embed for what an agent does.
 *
 * Texts are UTF-8, given by their first byte and their length : nothing ends with a zero byte, but the name of the
 * build. What the library gives (AmBytes) is its own : it is given back with am_agent_free.
 */
#ifndef AM_AGENT_H
#define AM_AGENT_H

#include <stddef.h>
#include <stdint.h>

/* Bytes the library made : `len` bytes at `ptr`. Given back with am_agent_free, once. */
typedef struct {
    uint8_t *ptr;
    size_t len;
    size_t cap;
} AmBytes;

/* What a message for the runner is (AmListener). */
#define AM_GONE 0    /* no message : the backend is gone */
#define AM_BACKEND 1 /* a frame of the backend the runner reads itself */
#define AM_AGENT 2   /* a message of the agent in this process */
#define AM_ANSWER 3  /* the answer of a call (am_agent_call), under its number */

/* What a runner says of itself (am_agent_attach). */
#define AM_REFS 2 /* it keeps the code it is sent under its number */

/*
 * A function of the runner which is handed each message, from a thread of the agent : it takes the message and
 * comes back at once. The bytes are the agent's, and gone when the function comes back.
 */
typedef void (*AmListener)(int32_t kind, uint64_t id, const uint8_t *text, size_t len);

/* The name of the sources the library was built from : sixteen hexadecimal digits, ended by a zero byte. */
const char *am_agent_build(void);

/*
 * Hands the pipe of the runner over to the agent : `input` and `output` are the descriptors the runner would read
 * its frames from and write them to, `runtime` what runs the runner ("bun 1.3.0"), `flags` what the runner says of
 * itself, `listener` the function every message is handed to.
 * 0 when the agent has the pipe ; -1 when it could not take it, with why in `error` (to be given back) : the runner
 * reads its pipe itself then. A runner without a listener is refused.
 */
int32_t am_agent_attach(int32_t input, int32_t output, const uint8_t *runtime, size_t runtime_len, uint32_t flags,
                        AmListener listener, AmBytes *error);

/*
 * A call of g.sys which is answered later, as a message AM_ANSWER with the number `id` : `api` is the call
 * ("db.getAll"), `args` what it was called with (JSON), `run` the run of the code, started by the agent (`local`) or
 * by the backend. 1 when the call was made, 0 when the core of the agent did not start : nothing answers.
 */
int32_t am_agent_call(int32_t local, uint64_t run, const uint8_t *api, size_t api_len, const uint8_t *args,
                      size_t args_len, uint64_t id);

/* A message the runner says : to the agent in this process (`local`), or to the backend. */
void am_agent_say(int32_t local, const uint8_t *frame, size_t len);

/* What the code printed : it goes to the console of its account. */
void am_agent_print(const uint8_t *text, size_t len);

/* Gives bytes of the library back. */
void am_agent_free(AmBytes bytes);

#endif
