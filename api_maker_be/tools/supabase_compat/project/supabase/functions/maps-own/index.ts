// Imports a name of the deno.json in its folder : asked by the story `functions`.
import word from 'in-its-folder'
Deno.serve(() => Response.json({ word }))
