// Imports a name of the deno.jsonc in its folder : asked by the story `functions`.
import word from 'in-jsonc'
Deno.serve(() => Response.json({ word }))
