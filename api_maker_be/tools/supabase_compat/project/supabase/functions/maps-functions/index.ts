// Imports a name of supabase/functions/deno.json : asked by the story `functions`.
import word from 'beside-functions'
Deno.serve(() => Response.json({ word }))
