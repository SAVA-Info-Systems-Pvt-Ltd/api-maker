# Golden answers

What a real Supabase answered to each test, normalized (`tests/support/normalize.ts`): one JSON file per case,
in a folder per test file, and `types/database.types.ts`.

They are written by `npm run test:record` on a local Supabase (phase P0 of
`dropin_replacement_of_supabase.md`, section 24), and read by every other run. API Maker passes a test when its answer equals the
recorded one. Never edit them by hand: record them again on Supabase.
