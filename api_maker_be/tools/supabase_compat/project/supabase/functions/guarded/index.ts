// Answers only who has a token : the Edge Runtime checks it (`verify_jwt`).
Deno.serve(() => Response.json({ in: true }))
