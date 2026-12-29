// A function which is an object with `fetch`, as other hosts take one : asked by the story `functions`.
export default { fetch: (request: Request) => Response.json({ exported: new URL(request.url).pathname }) }
